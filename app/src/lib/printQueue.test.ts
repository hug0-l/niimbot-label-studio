import { describe, expect, it } from 'vitest';
import {
  canCancelJob,
  canRetryJob,
  createPrintJob,
  nextQueuedJobIndex,
  pendingJobCount,
  PRINT_QUEUE_LIMIT,
  parsePrintQueue,
  serializePrintQueue,
  trimQueue,
  type PrintJob,
} from './printQueue';

describe('print queue', () => {
  it('creates a queued job with clamped copies', () => {
    const job = createPrintJob(
      { kind: 'batch', title: 'Merge', labels: ['a', 'b'], copies: 500 },
      'job-1',
      1000,
    );
    expect(job).toEqual({
      id: 'job-1',
      kind: 'batch',
      title: 'Merge',
      labels: ['a', 'b'],
      copies: 99,
      status: 'queued',
      createdAt: 1000,
      error: null,
      interrupted: false,
      gray: false,
    });
    expect(createPrintJob({ kind: 'label', title: 'One', labels: ['x'] }).copies).toBe(1);
    expect(createPrintJob({ kind: 'label', title: 'One', labels: ['x'], gray: true }).gray).toBe(
      true,
    );
    // Batch jobs always use the 1-bit path.
    expect(createPrintJob({ kind: 'batch', title: 'B', labels: ['x'], gray: true }).gray).toBe(
      false,
    );
    expect(parsePrintQueue(JSON.stringify([{ id: 'g', kind: 'label', title: 'G', labels: ['x'], gray: true }]))[0].gray).toBe(true);
  });

  it('round-trips queued jobs and strips done payloads', () => {
    const queued = createPrintJob({ kind: 'label', title: 'Waiting', labels: ['payload'] }, 'j1', 1);
    const done: PrintJob = {
      ...createPrintJob({ kind: 'label', title: 'Done', labels: ['payload'] }, 'j2', 2),
      status: 'done',
    };
    const restored = parsePrintQueue(serializePrintQueue([queued, done]));
    expect(restored).toHaveLength(2);
    expect(restored[0]).toEqual(queued);
    expect(restored[1].status).toBe('done');
    expect(restored[1].labels).toEqual([]);
    expect(canRetryJob(restored[1])).toBe(false);
  });

  it('turns a job that was printing at shutdown into failed/interrupted', () => {
    const raw = JSON.stringify([
      {
        id: 'j1',
        kind: 'label',
        title: 'Half done',
        labels: ['payload'],
        copies: 1,
        status: 'printing',
        createdAt: 5,
        error: null,
        interrupted: false,
      },
      {
        id: 'j2',
        kind: 'label',
        title: 'Still queued',
        labels: ['payload2'],
        copies: 1,
        status: 'queued',
        createdAt: 6,
      },
    ]);
    const restored = parsePrintQueue(raw);
    expect(restored[0].status).toBe('failed');
    expect(restored[0].interrupted).toBe(true);
    expect(restored[0].labels).toEqual(['payload']);
    expect(canRetryJob(restored[0])).toBe(true);
    expect(restored[1].status).toBe('queued');
    expect(pendingJobCount(restored)).toBe(1);
  });

  it('rejects malformed stored queues and empty queued jobs', () => {
    expect(parsePrintQueue(null)).toEqual([]);
    expect(parsePrintQueue('nope')).toEqual([]);
    expect(parsePrintQueue('{"jobs":[]}')).toEqual([]);
    expect(
      parsePrintQueue(
        JSON.stringify([
          null,
          { id: '' },
          { id: 'no-labels', kind: 'label', title: 'Empty', labels: [], copies: 1, status: 'queued' },
          { id: 'dup', kind: 'label', title: 'A', labels: ['x'], copies: 1, status: 'queued' },
          { id: 'dup', kind: 'label', title: 'B', labels: ['y'], copies: 1, status: 'queued' },
        ]),
      ).map((job) => [job.id, job.status, job.error]),
    ).toEqual([
      ['no-labels', 'failed', 'empty job'],
      ['dup', 'queued', null],
    ]);
  });

  it('picks the first queued job unless one is already printing', () => {
    const queued = createPrintJob({ kind: 'label', title: 'A', labels: ['a'] }, 'a', 1);
    const printing: PrintJob = {
      ...createPrintJob({ kind: 'label', title: 'B', labels: ['b'] }, 'b', 2),
      status: 'printing',
    };
    expect(nextQueuedJobIndex([queued])).toBe(0);
    expect(nextQueuedJobIndex([printing, queued])).toBe(-1);
    expect(nextQueuedJobIndex([printing])).toBe(-1);
  });

  it('allows cancel only before printing and retry only with a payload', () => {
    const queued = createPrintJob({ kind: 'label', title: 'A', labels: ['a'] }, 'a', 1);
    const printing: PrintJob = { ...queued, status: 'printing' };
    const failed: PrintJob = { ...queued, status: 'failed', error: 'x' };
    const cancelled: PrintJob = { ...queued, status: 'cancelled' };
    expect(canCancelJob(queued)).toBe(true);
    expect(canCancelJob(printing)).toBe(false);
    expect(canRetryJob(queued)).toBe(false);
    expect(canRetryJob(failed)).toBe(true);
    expect(canRetryJob(cancelled)).toBe(true);
    expect(canRetryJob({ ...failed, labels: [] })).toBe(false);
  });

  it('caps the history by dropping finished jobs before queued ones', () => {
    const jobs: PrintJob[] = [];
    for (let i = 0; i < PRINT_QUEUE_LIMIT; i += 1) {
      jobs.push(
        createPrintJob({ kind: 'label', title: `done-${i}`, labels: ['x'] }, `d${i}`, i),
      );
    }
    jobs[0] = { ...jobs[0], status: 'done' };
    const queued = createPrintJob({ kind: 'label', title: 'keep', labels: ['q'] }, 'keep', 999);
    const trimmed = trimQueue([...jobs, queued]);
    expect(trimmed).toHaveLength(PRINT_QUEUE_LIMIT);
    // The oldest finished job went first, the queued job survived.
    expect(trimmed.some((job) => job.id === 'd0')).toBe(false);
    expect(trimmed.some((job) => job.id === 'keep')).toBe(true);
  });
});

import { useCallback, useEffect, useRef, useState } from 'react';
import { useT } from '../i18n';
import { printBatch, printLabel } from '../lib/tauri';
import {
  PRINT_QUEUE_STORAGE_KEY,
  canCancelJob,
  canRetryJob,
  createPrintJob,
  nextQueuedJobIndex,
  parsePrintQueue,
  pendingJobCount,
  serializePrintQueue,
  trimQueue,
  type PrintJob,
} from '../lib/printQueue';

export type NotifyKind = 'info' | 'success' | 'error';

export interface PrintQueueController {
  jobs: PrintJob[];
  /** Jobs queued or printing. */
  pending: number;
  /** True while the backend is printing a job. */
  busy: boolean;
  enqueueLabel: (json: string, title: string, gray?: boolean) => string;
  enqueueBatch: (labels: string[], copies: number, title: string) => string;
  retry: (id: string) => void;
  cancel: (id: string) => void;
  remove: (id: string) => void;
  clearFinished: () => void;
}

function readStoredQueue(): PrintJob[] {
  try {
    return parsePrintQueue(
      typeof window !== 'undefined' ? window.localStorage.getItem(PRINT_QUEUE_STORAGE_KEY) : null,
    );
  } catch {
    return [];
  }
}

function writeStoredQueue(jobs: PrintJob[]): void {
  try {
    if (typeof window !== 'undefined') {
      window.localStorage.setItem(PRINT_QUEUE_STORAGE_KEY, serializePrintQueue(jobs));
    }
  } catch {
    // Persistence is best effort (private mode / quota).
  }
}

/**
 * Sequential print queue.
 *
 * Jobs run one at a time when the printer is connected and ready. When the
 * link drops (printer asleep, rebooted, out of range) the queue simply waits:
 * the printer hook reconnects with backoff and queued jobs resume afterwards.
 * Jobs queued in an earlier session are restored on load.
 */
export function usePrintQueue(
  canPrint: boolean,
  notify: (text: string, kind?: NotifyKind) => void,
  consolePort: string | null = null,
): PrintQueueController {
  const t = useT();
  const [jobs, setJobs] = useState<PrintJob[]>(() => readStoredQueue());
  const [tick, setTick] = useState(0);
  const jobsRef = useRef(jobs);
  const runningRef = useRef(false);
  const notifyRef = useRef(notify);
  const tRef = useRef(t);
  /** USB-CDC console port for the `#20001` R5 unlock (null = off). */
  const consolePortRef = useRef<string | null>(consolePort);
  notifyRef.current = notify;
  tRef.current = t;
  consolePortRef.current = consolePort;

  useEffect(() => {
    jobsRef.current = jobs;
    writeStoredQueue(jobs);
  }, [jobs]);

  useEffect(() => {
    if (!canPrint || runningRef.current) return;
    const index = nextQueuedJobIndex(jobsRef.current);
    if (index === -1) return;
    const job = jobsRef.current[index];
    runningRef.current = true;
    const patch = (update: Partial<PrintJob>) =>
      setJobs((previous) =>
        previous.map((entry) => (entry.id === job.id ? { ...entry, ...update } : entry)),
      );
    patch({ status: 'printing', error: null, interrupted: false });
    void (async () => {
      try {
        if (job.kind === 'batch') {
          await printBatch(job.labels, job.copies, consolePortRef.current);
        } else {
          for (const label of job.labels) {
            await printLabel(label, job.gray, consolePortRef.current);
          }
        }
        patch({ status: 'done', labels: [], error: null });
        notifyRef.current(tRef.current('queue.done', { title: job.title }), 'success');
      } catch (err) {
        const detail = err instanceof Error ? err.message : String(err);
        patch({ status: 'failed', error: detail });
        notifyRef.current(
          tRef.current('queue.failed', { title: job.title, error: detail }),
          'error',
        );
      } finally {
        runningRef.current = false;
        // Re-run this effect so the next queued job starts (setJobs alone may
        // be a no-op if the patch produced the same array reference).
        setTick((value) => value + 1);
      }
    })();
  }, [canPrint, jobs, tick]);

  const enqueue = useCallback((input: Parameters<typeof createPrintJob>[0]): string => {
    const job = createPrintJob(input);
    setJobs((previous) => trimQueue([...previous, job]));
    return job.id;
  }, []);

  const enqueueLabel = useCallback(
    (json: string, title: string, gray = false) =>
      enqueue({ kind: 'label', title, labels: [json], gray }),
    [enqueue],
  );

  const enqueueBatch = useCallback(
    (labels: string[], copies: number, title: string) =>
      enqueue({ kind: 'batch', title, labels, copies }),
    [enqueue],
  );

  const retry = useCallback((id: string) => {
    setJobs((previous) =>
      previous.map((job) =>
        job.id === id && canRetryJob(job)
          ? { ...job, status: 'queued', error: null, interrupted: false }
          : job,
      ),
    );
  }, []);

  const cancel = useCallback((id: string) => {
    setJobs((previous) =>
      previous.map((job) =>
        job.id === id && canCancelJob(job) ? { ...job, status: 'cancelled', error: null } : job,
      ),
    );
  }, []);

  const remove = useCallback((id: string) => {
    setJobs((previous) => previous.filter((job) => !(job.id === id && job.status !== 'printing')));
  }, []);

  const clearFinished = useCallback(() => {
    setJobs((previous) =>
      previous.filter((job) => job.status === 'queued' || job.status === 'printing'),
    );
  }, []);

  return {
    jobs,
    pending: pendingJobCount(jobs),
    busy: jobs.some((job) => job.status === 'printing'),
    enqueueLabel,
    enqueueBatch,
    retry,
    cancel,
    remove,
    clearFinished,
  };
}

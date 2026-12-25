// Print queue model and persistence helpers. Jobs are kept in the frontend
// so a queue can wait for a sleeping printer (auto-reconnect) and survive an
// app restart; the backend executes one print command at a time.

export type PrintJobStatus = 'queued' | 'printing' | 'done' | 'failed' | 'cancelled';

export interface PrintJob {
  id: string;
  kind: 'label' | 'batch';
  /** Display title (label name, or a mail-merge row summary). */
  title: string;
  /** Serialized label documents, one per printed label. */
  labels: string[];
  /** Copies sent with a batch job (the number of labels is `labels.length`). */
  copies: number;
  status: PrintJobStatus;
  createdAt: number;
  error: string | null;
  /** True when the app closed while the job was printing (never auto-retried). */
  interrupted: boolean;
  /** Use the printer's 16-level grayscale path (0x8d rows) for this job. */
  gray: boolean;
}

export const PRINT_QUEUE_STORAGE_KEY = 'niimbot.printQueue';
export const PRINT_QUEUE_LIMIT = 30;

let idCounter = 0;

export function nextJobId(now: number = Date.now()): string {
  idCounter += 1;
  const random = Math.floor(Math.random() * 0xffffff)
    .toString(36)
    .padStart(4, '0');
  return `job-${now.toString(36)}-${idCounter.toString(36)}-${random}`;
}

export interface NewJobInput {
  kind: 'label' | 'batch';
  title: string;
  labels: string[];
  copies?: number;
  /** Print through the 16-level grayscale path (label jobs only). */
  gray?: boolean;
}

export function createPrintJob(
  input: NewJobInput,
  id: string = nextJobId(),
  now: number = Date.now(),
): PrintJob {
  const copies = Math.max(1, Math.min(99, Math.round(input.copies ?? 1) || 1));
  return {
    id,
    kind: input.kind,
    title: input.title,
    labels: [...input.labels],
    copies,
    status: 'queued',
    createdAt: now,
    error: null,
    interrupted: false,
    gray: input.kind === 'label' && input.gray === true,
  };
}

const STATUSES: PrintJobStatus[] = ['queued', 'printing', 'done', 'failed', 'cancelled'];

function parseJob(raw: unknown): PrintJob | null {
  if (!raw || typeof raw !== 'object') return null;
  const o = raw as Record<string, unknown>;
  const id = typeof o.id === 'string' ? o.id.trim() : '';
  if (!id) return null;
  const labels = Array.isArray(o.labels)
    ? o.labels.filter((label): label is string => typeof label === 'string')
    : [];
  const kind = o.kind === 'batch' ? 'batch' : 'label';
  const status = STATUSES.includes(o.status as PrintJobStatus)
    ? (o.status as PrintJobStatus)
    : 'queued';
  const copies = Math.max(1, Math.min(99, Math.round(Number(o.copies)) || 1));
  const createdAt = Number(o.createdAt);
  return {
    id,
    kind,
    title: typeof o.title === 'string' && o.title ? o.title : id,
    labels,
    copies,
    status,
    createdAt: Number.isFinite(createdAt) ? createdAt : 0,
    error: typeof o.error === 'string' ? o.error : null,
    interrupted: o.interrupted === true,
    gray: o.gray === true,
  };
}

/**
 * Parse the persisted queue. A job that was printing when the app closed is
 * marked failed/interrupted instead of re-queued, so a label is never printed
 * twice without the user asking for a retry.
 */
export function parsePrintQueue(raw: string | null): PrintJob[] {
  if (!raw) return [];
  try {
    const data: unknown = JSON.parse(raw);
    if (!Array.isArray(data)) return [];
    const jobs: PrintJob[] = [];
    const seen = new Set<string>();
    for (const item of data) {
      const job = parseJob(item);
      if (!job || seen.has(job.id)) continue;
      seen.add(job.id);
      if (job.status === 'printing') {
        job.status = 'failed';
        job.interrupted = true;
      }
      // A queued job without a payload can never run; keep it as failed.
      if (job.status === 'queued' && job.labels.length === 0) {
        job.status = 'failed';
        job.error = 'empty job';
      }
      jobs.push(job);
    }
    return trimQueue(jobs);
  } catch {
    return [];
  }
}

/** Drop finished payloads and cap the history, preferring to keep queued jobs. */
export function trimQueue(jobs: PrintJob[], limit: number = PRINT_QUEUE_LIMIT): PrintJob[] {
  const out = jobs.map((job) =>
    job.status === 'done' || job.status === 'cancelled' ? { ...job, labels: [] } : job,
  );
  while (out.length > limit) {
    // Oldest finished job first; if none are finished drop the oldest job.
    const index = out.findIndex(
      (job) => job.status === 'done' || job.status === 'failed' || job.status === 'cancelled',
    );
    out.splice(index === -1 ? 0 : index, 1);
  }
  return out;
}

export function serializePrintQueue(jobs: PrintJob[]): string {
  return JSON.stringify(trimQueue(jobs));
}

/** Index of the next job the runner should pick, or -1. */
export function nextQueuedJobIndex(jobs: PrintJob[]): number {
  if (jobs.some((job) => job.status === 'printing')) return -1;
  return jobs.findIndex((job) => job.status === 'queued' && job.labels.length > 0);
}

/** Number of jobs still waiting (queued or printing). */
export function pendingJobCount(jobs: PrintJob[]): number {
  return jobs.filter((job) => job.status === 'queued' || job.status === 'printing').length;
}

/** Retry is offered for failed / cancelled jobs that still have a payload. */
export function canRetryJob(job: PrintJob): boolean {
  return (job.status === 'failed' || job.status === 'cancelled') && job.labels.length > 0;
}

/** Cancel is only possible before the backend starts printing. */
export function canCancelJob(job: PrintJob): boolean {
  return job.status === 'queued';
}

import type { PrintQueueController } from '../hooks/usePrintQueue';
import { useT } from '../i18n';
import { canCancelJob, canRetryJob } from '../lib/printQueue';

interface Props {
  queue: PrintQueueController;
}

/** Print queue list: per-job status (queued / printing / done / failed / cancelled). */
export function PrintQueuePanel({ queue }: Props) {
  const t = useT();
  const { jobs, pending } = queue;
  if (jobs.length === 0) return null;
  const visible = [...jobs].reverse();
  const hasFinished = jobs.some(
    (job) => job.status !== 'queued' && job.status !== 'printing',
  );

  return (
    <section className="section queue-section">
      <h3>
        {t('queue.title')}
        {pending > 0 ? ` · ${t('queue.pending', { count: pending })}` : ''}
      </h3>
      <ul className="queue-list">
        {visible.map((job) => {
          const kind = job.kind === 'batch' ? t('queue.kindBatch') : t('queue.kindLabel');
          const labels =
            job.labels.length > 0
              ? job.kind === 'batch'
                ? t('queue.labelsCount', { count: job.labels.length })
                : null
              : null;
          return (
            <li key={job.id} className={`queue-row ${job.status}`}>
              <div className="queue-info">
                <span className="queue-title">{job.title}</span>
                <span className="queue-meta">
                  {[kind, labels].filter(Boolean).join(' · ')}
                </span>
                {job.status === 'queued' && (
                  <span className="hint">{t('queue.waitingForPrinter')}</span>
                )}
                {job.interrupted && (
                  <span className="error-text">{t('queue.interrupted')}</span>
                )}
                {job.status === 'failed' && job.error && (
                  <span className="error-text">
                    {t('queue.failedDetail', { error: job.error })}
                  </span>
                )}
              </div>
              <div className="queue-side">
                <span className={`queue-status ${job.status}`}>
                  {t(`queue.status.${job.status}`)}
                </span>
                <div className="queue-actions">
                  {canRetryJob(job) && (
                    <button
                      type="button"
                      className="small-btn"
                      onClick={() => queue.retry(job.id)}
                    >
                      {t('queue.retry')}
                    </button>
                  )}
                  {canCancelJob(job) && (
                    <button
                      type="button"
                      className="small-btn"
                      onClick={() => queue.cancel(job.id)}
                    >
                      {t('queue.cancel')}
                    </button>
                  )}
                  {job.status !== 'queued' && job.status !== 'printing' && (
                    <button
                      type="button"
                      className="small-btn"
                      onClick={() => queue.remove(job.id)}
                    >
                      {t('queue.remove')}
                    </button>
                  )}
                </div>
              </div>
            </li>
          );
        })}
      </ul>
      {hasFinished && (
        <div className="btn-row">
          <button type="button" className="btn ghost" onClick={() => queue.clearFinished()}>
            {t('queue.clearFinished')}
          </button>
        </div>
      )}
    </section>
  );
}

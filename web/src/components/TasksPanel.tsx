import type { ClientStatus, TaskRecord } from '../types'
import { hhmm } from '../fmt'
import { Card, Empty, Pill, SectionHeading } from './ui'
import { findEntry } from './queueDetail'
import { useI18n } from '../i18n'

const th = 'pb-2.5 pr-5 text-left text-[11px] font-medium uppercase tracking-[0.08em] text-ink-4'
const td = 'py-2 pr-5 text-sm text-ink-2'

/** Where the ledger row's queue_name sits right now. A recorded
 *  `outcome` (write-once, lazily observed by `task show`) always
 *  wins; the live queue lists answer the rest — pending, running,
 *  or a terminal state still inside the recent window. `clients`
 *  still null means the first sweep has not landed, which is not
 *  the same verdict as "not found" — that renders unknown. */
function StatusCell({
  rec,
  clients,
}: {
  rec: TaskRecord
  clients: Record<string, ClientStatus> | null
}) {
  const { t } = useI18n()
  if (rec.outcome) {
    const ok = rec.outcome.state === 'done'
    return (
      <Pill tone={ok ? 'emerald' : 'rose'} title={rec.outcome.observed_at}>
        <span className="font-num">
          {t(ok ? 'queue.done' : 'queue.failed')} rc={rec.outcome.rc}
        </span>
      </Pill>
    )
  }
  if (clients === null) return <span className="text-ink-4">—</span>
  const found = findEntry(clients[rec.client]?.queues?.[rec.queue]?.report, rec.queue_name)
  switch (found?.state) {
    case 'pending':
      return <Pill tone="amber">{t('queue.pending')}</Pill>
    case 'running':
      return <Pill tone="signal">{t('queue.running')}</Pill>
    case 'done':
      return (
        <Pill tone="emerald">
          <span className="font-num">
            {t('queue.done')} rc={found.rc}
          </span>
        </Pill>
      )
    case 'failed':
      return (
        <Pill tone="rose">
          <span className="font-num">
            {t('queue.failed')} rc={found.rc}
          </span>
        </Pill>
      )
    default:
      return <Pill tone="zinc">{t('tasks.st.unknown')}</Pill>
  }
}

export function TasksPanel({
  tasks,
  clients,
}: {
  tasks: { entries?: TaskRecord[]; error?: string }
  clients: Record<string, ClientStatus> | null
}) {
  const { t } = useI18n()
  const entries = tasks.entries
  return (
    <div>
      <SectionHeading title={t('tasks.ledger')} count={entries?.length} />
      <Card className="p-0">
        {tasks.error ? (
          <Empty>{t('tasks.error', { err: tasks.error })}</Empty>
        ) : !entries ? (
          <Empty>{t('state.waitingSweep')}</Empty>
        ) : entries.length === 0 ? (
          <Empty>{t('tasks.none')}</Empty>
        ) : (
          <div className="overflow-x-auto px-5 py-3">
            <table className="w-full border-collapse">
              <thead>
                <tr className="border-b border-edge-soft">
                  <th className={th}>{t('tasks.col.queueName')}</th>
                  <th className={th}>{t('tasks.col.project')}</th>
                  <th className={th}>{t('tasks.col.route')}</th>
                  <th className={th}>{t('tasks.col.pushed')}</th>
                  <th className={th}>{t('tasks.col.state')}</th>
                </tr>
              </thead>
              <tbody>
                {entries.map((t) => {
                  // The whole row drills into the task detail page; the
                  // real <a> on the name keeps href semantics and a
                  // keyboard stop. Copy lives on the detail page title.
                  const href = `#/queues/${encodeURIComponent(t.client)}/${encodeURIComponent(t.queue)}/${encodeURIComponent(t.queue_name)}`
                  return (
                    <tr
                      key={t.id}
                      onClick={() => {
                        location.hash = href.slice(1)
                      }}
                      className="cursor-pointer border-b border-edge-soft transition-colors last:border-0 hover:bg-hover"
                    >
                      <td className={`${td} text-xs`}>
                        <a href={href} className="font-num px-1 -mx-1 text-ink-2">
                          {t.queue_name}
                        </a>
                      </td>
                      <td className={td}>{t.project}</td>
                      <td className={`${td} font-num text-xs`}>
                        {t.client}/{t.queue}
                      </td>
                      <td className={`${td} font-num text-xs text-ink-4`}>{hhmm(t.pushed_at)}</td>
                      <td className={td}>
                        <StatusCell rec={t} clients={clients} />
                      </td>
                    </tr>
                  )
                })}
              </tbody>
            </table>
          </div>
        )}
      </Card>
    </div>
  )
}

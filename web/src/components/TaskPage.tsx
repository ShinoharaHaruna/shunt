import { useEffect, useState } from 'react'
import type { ClientStatus, SpoolEntry } from '../types'
import { fetchScript, fetchSpool } from '../api'
import { shortTs } from '../fmt'
import { Card, CopyText, Dot, Empty, Muted, Pill } from './ui'
import { DeclaredChips, LogPane, UsageChips, findEntry } from './queueDetail'
import { useI18n } from '../i18n'

/** A task's script can outgrow the pane by an order of magnitude —
 *  past this many lines the body shows a head slice and the footer
 *  offers the rest, so one giant heredoc can't bury the log column. */
const SCRIPT_HEAD_LINES = 80

/** A task's task.sh, fetched once — unlike a running log the file
 *  never grows under you. `load` hides where the body comes from:
 *  a pushed task's script rides an ssh exec (`/api/script`), a
 *  staged one's is a server-local read (`/api/spool`). The
 *  `# shunt:`/`# shunt-env:` directive head tints signal — it's
 *  the rendered contract; other comment lines fade to muted. */
export function ScriptBlock({
  label,
  load,
}: {
  label: string
  load: () => Promise<{ ok: boolean; text?: string; error?: string }>
}) {
  const { t } = useI18n()
  const [text, setText] = useState<string | null>(null)
  const [err, setErr] = useState<string | null>(null)
  const [all, setAll] = useState(false)

  useEffect(() => {
    let cancelled = false
    load()
      .then((r) => {
        if (cancelled) return
        if (r.ok) {
          setText(r.text ?? '')
          setErr(null)
        } else {
          setErr(r.error ?? t('probe.unknownError'))
        }
      })
      .catch((e: unknown) => {
        if (!cancelled) setErr(e instanceof Error ? e.message : String(e))
      })
    return () => {
      cancelled = true
    }
  }, [load])

  const tint = (line: string): string => {
    if (/^\s*#\s*shunt(-env)?:/.test(line)) return 'text-signal-fg'
    if (/^\s*#/.test(line)) return 'text-ink-4'
    return 'text-ink-2'
  }

  const lines = text?.split('\n') ?? []
  const shown = all ? lines : lines.slice(0, SCRIPT_HEAD_LINES)

  return (
    <div className="rounded-xl border border-edge bg-canvas/60 p-3">
      <div className="mb-2 flex items-center gap-2 text-[11px]">
        <Dot tone="signal" />
        <span className="font-num text-ink-2">{label}</span>
        <Muted>{t('common.script')}</Muted>
      </div>
      <div className="max-h-[36rem] overflow-y-auto pr-1">
        {err ? (
          <Empty>{err}</Empty>
        ) : text === null ? (
          <Empty>{t('state.loading')}</Empty>
        ) : text === '' ? (
          <Empty>{t('state.scriptEmpty')}</Empty>
        ) : (
          <pre className="font-num whitespace-pre-wrap text-[11px] leading-relaxed">
            {shown.map((l, i) => (
              <div key={i} className={tint(l)}>
                {l}
              </div>
            ))}
          </pre>
        )}
      </div>
      {lines.length > SCRIPT_HEAD_LINES && (
        <button
          onClick={() => setAll((v) => !v)}
          className="font-num mt-2 rounded px-1.5 text-[10px] text-ink-4 transition-colors hover:text-ink-2"
        >
          {all ? t('task.collapse') : t('task.showAll', { n: lines.length })}
        </button>
      )}
    </div>
  )
}

/** A staged task's detail (`#/spool/<id>`) — the same lifecycle
 *  page as TaskPage, one stage earlier: nothing has reached the
 *  box yet, so there is no log and the script is a server-local
 *  read. Meta comes from the snapshot's spool section; an entry
 *  that vanished mid-view was likely pushed — the ledger holds it. */
export function SpoolPage({ id, spool }: { id: string; spool?: SpoolEntry[] }) {
  const { t } = useI18n()
  const entry = spool?.find((e) => e.id === id)
  const m = entry?.meta
  const declared = {
    gpu_mem_mb: m?.gpu_mem_mb ?? undefined,
    ram_mb: m?.ram_mb ?? undefined,
    cpu_cores: m?.cpu_cores ?? undefined,
    retry: m?.retry ?? undefined,
  }
  const metaRows: [string, string | undefined][] = [
    [t('spool.col.project'), entry?.project],
    [t('spool.col.route'), entry ? `${entry.client}→${entry.queue}` : undefined],
    [t('spool.col.slug'), m?.slug],
    [t('spool.col.submitted'), entry ? shortTs(entry.submitted_at) : undefined],
    [t('spool.col.workdir'), m?.workdir ?? undefined],
    [t('spool.col.cmd'), m?.cmd?.length ? m.cmd.join(' ') : undefined],
    [t('spool.col.timeout'), m?.timeout_s ? `${m.timeout_s}s` : undefined],
    [t('spool.col.retry'), m?.retry ? `${m.retry}` : undefined],
  ]
  return (
    <div>
      <a href="#/tasks" className="text-[11px] text-ink-4 transition-colors hover:text-ink-2">
        ‹ {t('nav.tasks')}
      </a>
      <div className="mt-2 flex min-w-0 flex-wrap items-center gap-2">
        <h2 className="text-lg font-semibold tracking-tight text-ink-1">
          <CopyText text={id} />
        </h2>
        <Pill tone="signal">{t('spool.staged')}</Pill>
        {entry?.hold != null && (
          <Pill tone="amber">
            {entry.hold ? t('spool.heldReason', { reason: entry.hold }) : t('spool.held')}
          </Pill>
        )}
        {entry?.hold_on_box != null && (
          <Pill tone="amber">
            {entry.hold_on_box
              ? t('spool.heldReason', { reason: entry.hold_on_box })
              : t('spool.held')}
          </Pill>
        )}
      </div>
      {entry === undefined && <Muted className="mt-1 block text-[11px]">{t('spool.gone')}</Muted>}
      <dl className="mt-4 grid max-w-2xl grid-cols-[auto_1fr] gap-x-6 gap-y-1 text-[12px]">
        {metaRows.map(([k, v]) => (
          <div key={k} className="contents">
            <dt className="text-ink-4">{k}</dt>
            <dd className="font-num min-w-0 truncate text-ink-2" title={v}>
              {v ?? '—'}
            </dd>
          </div>
        ))}
      </dl>
      {(declared.gpu_mem_mb ?? declared.ram_mb ?? declared.cpu_cores ?? declared.retry) !==
        undefined && (
        <div className="mt-3 flex flex-wrap gap-1.5">
          <DeclaredChips d={declared} />
        </div>
      )}
      <div className="mt-6 grid gap-4 lg:grid-cols-2">
        <ScriptBlock label={`${id}.sh`} load={() => fetchSpool(id)} />
        <div className="flex items-center justify-center rounded-xl border border-edge bg-canvas/60 p-3">
          <Muted>{t('task.noLog')}</Muted>
        </div>
      </div>
    </div>
  )
}

export function TaskPage({
  clients,
  snapAt,
  client,
  queue,
  task,
}: {
  clients: Record<string, ClientStatus> | null
  snapAt: number
  client: string
  queue: string
  task: string
}) {
  const { t } = useI18n()
  if (clients === null) {
    return (
      <Card>
        <Empty>{t('state.waitingSweep')}</Empty>
      </Card>
    )
  }
  const found = findEntry(clients[client]?.queues?.[queue]?.report, task)
  const enc = encodeURIComponent
  return (
    <div>
      <a
        href={`#/queues/${enc(client)}/${enc(queue)}`}
        className="text-[11px] text-ink-4 transition-colors hover:text-ink-2"
      >
        ‹ {client}/{queue}
      </a>
      <div className="mt-2 flex min-w-0 flex-wrap items-center gap-2">
        <h2 className="text-lg font-semibold tracking-tight text-ink-1">
          <CopyText text={task} />
        </h2>
        {found?.state === 'pending' && <Pill tone="amber">{t('queue.pending')}</Pill>}
        {found?.state === 'running' && <Pill tone="signal">{t('queue.running')}</Pill>}
        {(found?.state === 'done' || found?.state === 'failed') && (
          <>
            <Pill>{found.state === 'done' ? t('queue.done') : t('queue.failed')}</Pill>
            <Pill tone={found.rc === 0 && found.state === 'done' ? 'emerald' : 'rose'}>
              <span className="font-num">rc={found.rc}</span>
            </Pill>
          </>
        )}
        {found?.held && (
          <Pill tone="amber">
            {found.holdReason
              ? t('spool.heldReason', { reason: found.holdReason })
              : t('spool.held')}
          </Pill>
        )}
      </div>
      {found === null && <Muted className="mt-1 block text-[11px]">{t('task.notInSnap')}</Muted>}
      <div className="mt-5">
        <Muted className="mb-1.5 block text-[11px] uppercase tracking-widest">
          {t('task.declared')}
        </Muted>
        <div className="flex flex-wrap gap-1.5">
          {found ? <DeclaredChips d={found.declared} /> : <Muted>—</Muted>}
        </div>
      </div>
      <div className="mt-4">
        <Muted className="mb-1.5 block text-[11px] uppercase tracking-widest">
          {t('task.usage')}
        </Muted>
        <div className="flex flex-wrap gap-1.5">
          {found?.usage ? (
            <>
              <UsageChips u={found.usage} />
              <Pill>
                <span className="font-num">{t('task.samples', { n: found.usage.samples })}</span>
              </Pill>
            </>
          ) : (
            <Muted>—</Muted>
          )}
        </div>
      </div>
      <div className="mt-6 grid gap-4 lg:grid-cols-2">
        <ScriptBlock label="task.sh" load={() => fetchScript(client, queue, task)} />
        {found?.state === 'pending' ? (
          <div className="flex items-center justify-center rounded-xl border border-edge bg-canvas/60 p-3">
            <Muted>{t('task.noLog')}</Muted>
          </div>
        ) : (
          <LogPane
            client={client}
            queue={queue}
            pattern={task}
            snapAt={snapAt}
            bodyClass="max-h-[36rem]"
          />
        )}
      </div>
    </div>
  )
}

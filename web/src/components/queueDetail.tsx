import { useEffect, useRef, useState } from 'react'
import type { Declared, EntryDetail, ExitRecord, StatusReport, TaskUsage } from '../types'
import { mibToGib } from '../fmt'
import { fetchLogs } from '../api'
import { Bar, Dot, Empty, Muted, Pill } from './ui'
import type { Tone } from './ui'
import { useI18n } from '../i18n'

export interface Found {
  state: 'pending' | 'running' | 'done' | 'failed'
  declared: Declared
  usage: TaskUsage | null
  rc?: number
  held?: boolean
  holdReason?: string | null
}

/** A task can sit in any of the four tracks; find which one and
 *  normalize EntryDetail vs ExitRecord into one shape. A null here
 *  is not an error — task files persist after the entry rolls off
 *  `done_recent`, and script/log fetches still succeed. */
export function findEntry(rep: StatusReport | null | undefined, task: string): Found | null {
  if (!rep) return null
  const p = rep.pending_detail.find((e) => e.name === task)
  if (p)
    return {
      state: 'pending',
      declared: p.declared,
      usage: p.usage,
      held: p.held,
      holdReason: p.hold_reason,
    }
  const r = rep.running_detail.find((e) => e.name === task)
  if (r)
    return {
      state: 'running',
      declared: r.declared,
      usage: r.usage,
      held: r.held,
      holdReason: r.hold_reason,
    }
  const d = rep.done_recent.find((e) => e.name === task)
  if (d) return { state: 'done', declared: d.declared, usage: d.usage, rc: d.rc }
  const f = rep.failed_recent.find((e) => e.name === task)
  if (f) return { state: 'failed', declared: f.declared, usage: f.usage, rc: f.rc }
  return null
}

function barTone(pct: number): Tone {
  return pct > 95 ? 'rose' : pct > 80 ? 'amber' : 'signal'
}

function GaugeRow({
  label,
  pct,
  display,
  title,
}: {
  label: string
  pct: number | null
  display: string
  title?: string
}) {
  return (
    <div className="flex items-center gap-3">
      <span className="w-16 shrink-0 text-[11px] text-ink-4" title={title}>
        {label}
      </span>
      <Bar pct={pct} tone={pct != null ? barTone(pct) : 'zinc'} />
      <span className="num-display w-28 shrink-0 text-right text-base text-ink-1">{display}</span>
    </div>
  )
}

export function ResourceBlock({ report, cores }: { report: StatusReport; cores?: number }) {
  const { t } = useI18n()
  const r = report.resources
  if (!r) return null
  const ramPct =
    r.ram_total_mb != null && r.ram_free_mb != null
      ? ((r.ram_total_mb - r.ram_free_mb) / r.ram_total_mb) * 100
      : null
  const diskPct =
    r.disk_free_mb != null && r.disk_total_mb != null
      ? ((r.disk_total_mb - r.disk_free_mb) / r.disk_total_mb) * 100
      : null
  return (
    <div className="mt-3 space-y-2.5">
      {r.gpus.map((g) => {
        const vramUsed =
          g.mem_total_mb != null && g.mem_free_mb != null ? g.mem_total_mb - g.mem_free_mb : null
        const vramPct =
          vramUsed != null && g.mem_total_mb ? (vramUsed / g.mem_total_mb) * 100 : null
        return (
          <div key={g.uuid} className="space-y-1.5">
            <div className="flex items-baseline gap-2 text-[11px]">
              <span className="font-num text-ink-3">GPU{g.index}</span>
              <span className="truncate text-ink-4" title={g.name}>
                {g.name}
              </span>
            </div>
            <GaugeRow
              label={t('res.gpuUtil')}
              pct={g.util_pct}
              display={g.util_pct != null ? `${g.util_pct}%` : '—'}
            />
            {g.mem_total_mb != null && (
              <GaugeRow
                label={t('res.vram')}
                pct={vramPct}
                display={
                  vramUsed != null ? `${mibToGib(vramUsed)}/${mibToGib(g.mem_total_mb)}G` : '—'
                }
              />
            )}
          </div>
        )
      })}
      {r.ram_total_mb != null && (
        <GaugeRow
          label={t('res.ram')}
          pct={ramPct}
          display={
            r.ram_free_mb != null
              ? `${mibToGib(r.ram_total_mb - r.ram_free_mb)}/${mibToGib(r.ram_total_mb)}G`
              : '—'
          }
        />
      )}
      {r.disk_total_mb != null && (
        <GaugeRow
          label={t('res.disk')}
          title={r.disk_mount ?? undefined}
          pct={diskPct}
          display={
            r.disk_free_mb != null
              ? `${mibToGib(r.disk_total_mb - r.disk_free_mb)}/${mibToGib(r.disk_total_mb)}G`
              : '—'
          }
        />
      )}
      {r.load1 != null && (
        <div className="flex items-center gap-3">
          <span className="w-16 shrink-0 text-[11px] text-ink-4" title={t('res.loadAvgTitle')}>
            {t('res.loadAvg')}
          </span>
          <span className="num-display text-base text-ink-1">
            {r.load1.toFixed(1)}
            {cores != null && <span className="text-ink-4"> {t('res.cores', { n: cores })}</span>}
          </span>
        </div>
      )}
    </div>
  )
}

export function DeclaredChips({ d }: { d: EntryDetail['declared'] }) {
  const { t } = useI18n()
  return (
    <>
      {d.gpu_mem_mb != null && <Pill>{t('decl.gpu', { v: mibToGib(d.gpu_mem_mb) })}</Pill>}
      {d.ram_mb != null && <Pill>{t('decl.ram', { v: mibToGib(d.ram_mb) })}</Pill>}
      {d.cpu_cores != null && <Pill>{t('decl.cpu', { n: d.cpu_cores })}</Pill>}
      {d.retry != null && <Pill>{t('decl.retry', { n: d.retry })}</Pill>}
    </>
  )
}

export function UsageChips({ u }: { u: NonNullable<EntryDetail['usage']> }) {
  const { t } = useI18n()
  return (
    <>
      {Object.entries(u.peak_vram_mb).map(([k, v]) => (
        <Pill key={k} tone="zinc">
          <span className="font-num">
            {t('res.peakVram', { gpu: `GPU${k}` })} {mibToGib(v)}G
          </span>
        </Pill>
      ))}
      <Pill tone="zinc">
        <span className="font-num">
          {t('res.peakRam')} {mibToGib(u.peak_ram_mb)}G
        </span>
      </Pill>
      <Pill tone="zinc">
        <span className="font-num">{t('res.coreTime', { m: Math.floor(u.cpu_seconds / 60) })}</span>
      </Pill>
    </>
  )
}

/** Expandable pending/running entry list with declared+usage chips.
 *  The whole row drills into the task detail page via `onOpen`;
 *  click-to-copy lives there on the page title. */
export function EntryList({
  label,
  entries,
  onOpen,
}: {
  label: string
  entries: EntryDetail[]
  onOpen?: (name: string) => void
}) {
  const { t } = useI18n()
  if (entries.length === 0) return null
  return (
    <details className="group">
      <summary className="flex cursor-pointer select-none items-center gap-1.5 text-[11px] text-ink-4 transition-colors hover:text-ink-2">
        <span className="caret text-[9px]">▶</span> {label}
        <span className="font-num text-ink-4">{entries.length}</span>
      </summary>
      <div className="detail-body">
        <div>
          <ul className="mt-1.5 space-y-1.5">
            {entries.map((e) => (
              <li
                key={e.name}
                role={onOpen ? 'button' : undefined}
                tabIndex={onOpen ? 0 : undefined}
                onClick={onOpen ? () => onOpen(e.name) : undefined}
                onKeyDown={
                  onOpen
                    ? (ev) => {
                        if (ev.key === 'Enter' || ev.key === ' ') {
                          ev.preventDefault()
                          onOpen(e.name)
                        }
                      }
                    : undefined
                }
                className={`group/entry rounded-lg bg-hover px-2.5 py-1.5 ring-1 ring-edge-soft transition-all duration-150 ${
                  onOpen ? 'cursor-pointer hover:bg-hover-2 hover:ring-edge' : ''
                }`}
              >
                <span className="font-num text-xs text-ink-2">{e.name}</span>
                <div className="mt-1 flex flex-wrap gap-1">
                  {e.held && (
                    <Pill tone="amber">
                      {e.hold_reason
                        ? t('spool.heldReason', { reason: e.hold_reason })
                        : t('spool.held')}
                    </Pill>
                  )}
                  <DeclaredChips d={e.declared} />
                  {e.usage && <UsageChips u={e.usage} />}
                </div>
              </li>
            ))}
          </ul>
        </div>
      </div>
    </details>
  )
}

export function RecentList({
  label,
  tone,
  items,
  onOpen,
}: {
  label: string
  tone: 'emerald' | 'rose'
  items: ExitRecord[]
  onOpen?: (name: string) => void
}) {
  if (items.length === 0) return null
  return (
    <div className="flex flex-wrap items-center gap-x-2 gap-y-1 text-[11px]">
      <Muted>{label}</Muted>
      {items.slice(0, 6).map((x) => (
        <span
          key={x.name}
          role={onOpen ? 'button' : undefined}
          tabIndex={onOpen ? 0 : undefined}
          onClick={onOpen ? () => onOpen(x.name) : undefined}
          onKeyDown={
            onOpen
              ? (ev) => {
                  if (ev.key === 'Enter' || ev.key === ' ') {
                    ev.preventDefault()
                    onOpen(x.name)
                  }
                }
              : undefined
          }
          className={`inline-flex items-center gap-1 rounded-md px-1 -mx-1 transition-colors ${
            onOpen ? 'cursor-pointer hover:bg-hover-2' : ''
          }`}
        >
          <span className="font-num max-w-36 truncate text-ink-3">{x.name}</span>
          <Pill tone={x.rc === 0 && tone === 'emerald' ? 'emerald' : 'rose'}>
            <span className="font-num">rc={x.rc}</span>
          </Pill>
        </span>
      ))}
      {items.length > 6 && <Muted>+{items.length - 6}</Muted>}
    </div>
  )
}

/** Live-ish log tail: fetches on open and again on every snapshot
 *  tick — a running task's log grows under you. Line-level tinting
 *  marks errors rose and progress lines signal. */
export function LogPane({
  client,
  queue,
  pattern,
  snapAt,
  onClose,
  bodyClass = 'max-h-72',
}: {
  client: string
  queue: string | null
  pattern: string | null
  snapAt: number
  /** Absent on the task page — a dedicated page has nothing to close. */
  onClose?: () => void
  /** Scroll cap for the body — the task page wants a taller pane
   *  than the 18rem inline variant. */
  bodyClass?: string
}) {
  const { t } = useI18n()
  const [tail, setTail] = useState(200)
  const [text, setText] = useState<string | null>(null)
  const [err, setErr] = useState<string | null>(null)
  const box = useRef<HTMLDivElement>(null)
  const stick = useRef(true)
  const inFlight = useRef(false)

  useEffect(() => {
    // A snapAt tick landing mid-fetch must skip: each fetch is a
    // remote ssh op, and overlapping polls would stack handshakes
    // on a slow password-auth client instead of taking turns.
    if (inFlight.current) return
    let cancelled = false
    inFlight.current = true
    fetchLogs(client, queue, pattern, tail)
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
      .finally(() => {
        inFlight.current = false
      })
    return () => {
      cancelled = true
    }
  }, [client, queue, pattern, tail, snapAt])

  useEffect(() => {
    const el = box.current
    if (el && stick.current) el.scrollTop = el.scrollHeight
  }, [text])

  const tint = (line: string): string => {
    if (/\b(error|traceback|failed|panic|exception)\b/i.test(line)) return 'text-[var(--c-rse)]'
    if (/\b(step|puzzle|epoch|iter|batch|solved|progress|gen|fitness|loss|eval|acc)\b/i.test(line))
      return 'text-signal-fg'
    return 'text-ink-3'
  }

  return (
    <div className="mt-3 rounded-xl border border-edge bg-canvas/60 p-3">
      <div className="mb-2 flex items-center gap-2 text-[11px]">
        <Dot tone="signal" pulse />
        <span className="font-num text-ink-2">{pattern ?? t('common.daemon')}</span>
        <Muted>{t('common.logTail')}</Muted>
        <span className="flex-1" />
        {[100, 200, 500, 1000].map((n) => (
          <button
            key={n}
            onClick={() => setTail(n)}
            className={`font-num rounded px-1.5 text-[10px] transition-colors ${tail === n ? 'bg-hover-2 text-ink-1' : 'text-ink-4 hover:text-ink-2'}`}
          >
            {n}
          </button>
        ))}
        {onClose && (
          <button
            onClick={onClose}
            className="ml-1 rounded px-1.5 text-[11px] text-ink-4 transition-colors hover:bg-hover-2 hover:text-ink-2"
          >
            ✕
          </button>
        )}
      </div>
      <div
        ref={box}
        onScroll={(e) => {
          const el = e.currentTarget
          stick.current = el.scrollHeight - el.scrollTop - el.clientHeight < 24
        }}
        className={`${bodyClass} overflow-y-auto pr-1`}
      >
        {err ? (
          <Empty>{err}</Empty>
        ) : text === null ? (
          <Empty>{t('state.loading')}</Empty>
        ) : text === '' ? (
          <Empty>{t('state.logEmpty')}</Empty>
        ) : (
          <pre className="font-num whitespace-pre-wrap text-[11px] leading-relaxed">
            {text.split('\n').map((l, i) => (
              <div key={i} className={tint(l)}>
                {l}
              </div>
            ))}
          </pre>
        )}
      </div>
    </div>
  )
}

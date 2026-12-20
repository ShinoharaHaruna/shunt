import type { Binding, ClientStatus, ProjectEntry } from '../types'
import { Card, CopyText, Dot, Empty, Muted, Pill, SectionHeading } from './ui'
import { useI18n } from '../i18n'

type Clients = Record<string, ClientStatus> | null

/** Reachability dot for a bound client. `clients === null` means the
 *  slow sweep has not answered yet — the binding renders neutral
 *  rather than pre-judging it down. */
function bindTone(c: ClientStatus | undefined): 'signal' | 'rose' | 'zinc' {
  if (c?.reachable === true) return 'signal'
  if (c?.reachable === false) return 'rose'
  return 'zinc'
}

function EnvPills({ env }: { env: Record<string, string> }) {
  const keys = Object.keys(env)
  if (keys.length === 0) return null
  return (
    <span className="flex flex-wrap gap-1">
      {keys.map((k) => (
        <Pill key={k}>
          <span className="font-num max-w-56 truncate" title={`${k}=${env[k]}`}>
            {k}={env[k]}
          </span>
        </Pill>
      ))}
    </span>
  )
}

/** One `[[bind]]` edge — a deep link into the bound queue's page.
 *  A client absent from the registry snapshot is a dangling edge and
 *  says so instead of rendering as just another down box. */
function BindingRow({ b, clients }: { b: Binding; clients: Clients }) {
  const { t } = useI18n()
  const c = clients?.[b.client]
  const dangling = clients !== null && c === undefined
  return (
    <div>
      <a
        href={`#/queues/${encodeURIComponent(b.client)}/${encodeURIComponent(b.queue)}`}
        className="group flex items-center gap-2.5 rounded-lg px-2 py-1.5 text-[12px] transition-colors hover:bg-hover"
      >
        <Dot tone={dangling ? 'rose' : bindTone(c)} />
        <span className="font-num shrink-0 text-ink-2">{b.client}</span>
        <Muted className="font-num text-[11px] uppercase tracking-[0.08em]">{b.queue}</Muted>
        {dangling && <Pill tone="rose">{t('projects.unbound')}</Pill>}
        <span className="flex-1" />
        <span className="font-num max-w-48 truncate text-[11px] text-ink-4" title={b.workdir}>
          {b.workdir}
        </span>
        <span className="text-[10px] text-ink-4 opacity-0 transition-opacity group-hover:opacity-100">
          →
        </span>
      </a>
      {Object.keys(b.env).length > 0 && (
        <div className="mt-0.5 pl-6">
          <EnvPills env={b.env} />
        </div>
      )}
    </div>
  )
}

function ProjectCard({ project, clients }: { project: ProjectEntry; clients: Clients }) {
  const { t } = useI18n()
  const defaultEnv = project.defaults?.env ?? {}
  return (
    <Card>
      <div className="mb-1.5 flex flex-wrap items-center gap-x-2 gap-y-1">
        <h3 className="shrink-0 text-[15px] font-semibold tracking-tight text-ink-1">
          <CopyText text={project.name} />
        </h3>
        <span className="flex-1" />
        {project.repo && (
          <CopyText text={project.repo} className="max-w-64 text-[11px] text-ink-4" />
        )}
      </div>
      {project.desc && <p className="text-[13px] text-ink-3">{project.desc}</p>}
      <div className="mt-3 space-y-1 border-t border-edge-soft pt-2.5">
        {project.bind.length === 0 && (
          <Muted className="px-2 text-[11px]">{t('projects.noBindings')}</Muted>
        )}
        {project.bind.map((b) => (
          <BindingRow key={`${b.client}/${b.queue}`} b={b} clients={clients} />
        ))}
      </div>
      {Object.keys(defaultEnv).length > 0 && (
        <div className="mt-2.5 flex items-center gap-2 px-2">
          <Muted className="shrink-0 text-[10px] uppercase tracking-[0.14em]">
            {t('projects.defaultEnv')}
          </Muted>
          <EnvPills env={defaultEnv} />
        </div>
      )}
    </Card>
  )
}

/** Registry projects — what the fleet is for. Each card lists the
 *  project's client+queue bindings with live reachability borrowed
 *  from the clients section; `clients === null` (pre-sweep) renders
 *  every binding neutral. */
export function ProjectsPanel({
  projects,
  clients,
}: {
  projects?: { entries?: ProjectEntry[]; error?: string }
  clients: Clients
}) {
  const { t } = useI18n()
  const entries = projects?.entries ?? []
  return (
    <div>
      <SectionHeading title={t('nav.projects')} count={entries.length || undefined} />
      {projects === undefined ? (
        <Card>
          <Empty>{t('state.waitingSweep')}</Empty>
        </Card>
      ) : projects.error ? (
        <Card>
          <Empty>{t('projects.error', { err: projects.error })}</Empty>
        </Card>
      ) : entries.length === 0 ? (
        <Card>
          <Empty>{t('projects.none')}</Empty>
        </Card>
      ) : (
        <div className="grid gap-4 xl:grid-cols-2">
          {entries.map((p) => (
            <ProjectCard key={p.name} project={p} clients={clients} />
          ))}
        </div>
      )}
    </div>
  )
}

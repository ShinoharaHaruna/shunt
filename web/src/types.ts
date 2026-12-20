// Wire contract for `shunt serve` — snapshot pushes over /ws, room detail over /api.

export interface Snapshot {
  type: 'snapshot'
  protocol: number
  server: string
  ts: string | null
  clients: Record<string, ClientStatus> | null
  local: LocalSection | null
}

export interface LocalSection {
  spool: { entries?: SpoolEntry[]; error?: string }
  tasks: { entries?: TaskRecord[]; error?: string }
  rooms: Listings | { error: string }
  projects: { entries?: ProjectEntry[]; error?: string }
}

/** Registry project row — `[[bind]]` edges tie a project to a
 *  client+queue with a workdir and env overlay (design.md §4.1). */
export interface ProjectEntry {
  name: string
  desc: string
  repo: string
  defaults: { env: Record<string, string> }
  bind: Binding[]
}

export interface Binding {
  client: string
  queue: string
  workdir: string
  env: Record<string, string>
}

export interface ClientStatus {
  reachable: boolean
  queues: Record<string, QueueStatus>
  report?: StatusReport | null
  error?: string | null
  billing?: { hourly: number; currency: string } | null
  expire?: string | null
  expires_in_s?: number | null
  connect_failures?: number | null
  endpoint_rotates: boolean
  facts?: Record<string, unknown> | null
  /** Present when a background sweep chose not to touch the row: the
   *  card reports the registry's own data and `queues` is empty
   *  because nobody asked (see ProbeSkip). */
  skip?: ProbeSkip | null
  inactive?: {
    reason: 'disabled' | 'expired' | 'quarantined'
    consecutive_failures?: number
  } | null
}

/** Why a background sweep skipped a client — mirrors the server's
 *  `ProbeSkip` reasons. `gave_up` remains accepted for older servers. */
export interface ProbeSkip {
  reason: 'disabled' | 'expired' | 'backoff' | 'quarantined' | 'gave_up'
  fails?: number | null
  retry_in_s?: number | null
}

export interface QueueStatus {
  qroot: string
  reachable: boolean
  report?: StatusReport | null
  error?: string | null
  /** Remediation sentence carried alongside `error` on failure. */
  hint?: string | null
  compat?: string | null
}

export interface StatusReport {
  protocol: number
  daemon: { alive: boolean; pid: number | null; ver: string | null; bin: string | null }
  workers: { value: number; source: string }
  running: string[]
  pending: string[]
  done_recent: ExitRecord[]
  failed_recent: ExitRecord[]
  stop: boolean
  shutdown: { armed: boolean; grace_s: number; cmd: string }
  resources?: {
    gpus: {
      index: number
      uuid: string
      name: string
      mem_total_mb: number | null
      mem_free_mb: number | null
      util_pct: number | null
    }[]
    ram_total_mb: number | null
    ram_free_mb: number | null
    load1: number | null
    disk_total_mb: number | null
    disk_free_mb: number | null
    disk_mount: string | null
  } | null
  pending_detail: EntryDetail[]
  running_detail: EntryDetail[]
  needs_glibc?: string | null
}

export interface EntryDetail {
  name: string
  declared: Declared
  usage: TaskUsage | null
  held?: boolean
  hold_reason?: string | null
}

export interface Declared {
  gpu_mem_mb?: number
  ram_mb?: number
  cpu_cores?: number
  retry?: number
}

export interface TaskUsage {
  peak_vram_mb: Record<string, number>
  peak_ram_mb: number
  cpu_seconds: number
  samples: number
}

export interface ExitRecord {
  name: string
  rc: number
  usage: TaskUsage | null
  declared: Declared
}

export interface SpoolEntry {
  id: string
  project: string
  client: string
  queue: string
  qroot?: string | null
  hold?: string | null
  hold_on_box?: string | null
  meta: TaskMeta
  submitted_at: string
}

/** The staged task spec — rendered by `stage()` into the task.sh
 *  head directives; declared resources are annotations only. */
export interface TaskMeta {
  id?: string | null
  slug: string
  guard?: string | null
  workdir?: string | null
  env?: Record<string, string>
  cmd?: string[]
  timeout_s?: number | null
  retry?: number | null
  retry_delay_s?: number | null
  gpu_mem_mb?: number | null
  ram_mb?: number | null
  cpu_cores?: number | null
}

export interface TaskRecord {
  id: string
  project: string
  client: string
  queue: string
  qroot?: string | null
  slug: string
  queue_name: string
  submitted_at: string
  pushed_at: string
  outcome?: { state: string; rc: number; observed_at: string } | null
}

export interface Listings {
  label: string
  rooms: RoomView[]
  suggested: { endpoint: string; clients: string[]; projects: string[] }[]
  archived: string[]
}

export interface RoomView {
  name: string
  created_at: string
  members: string[]
  stale: string[]
  clients: string[]
  msgs: number
  unread_msgs?: number | null
  decision?: { ts: string; author: string; note: string } | null
}

export interface RoomMsg {
  n: number
  author: string
  ts: string
  body_md: string
  member: boolean
  summary_through: number | null
}

export interface RoomDetail {
  room: RoomView
  msgs: RoomMsg[]
}

export type Page = 'machines' | 'projects' | 'queues' | 'tasks' | 'rooms'

export interface Route {
  page: Page
  /** '#/queues/<client>/<queue>' selection. */
  client?: string
  queue?: string
  /** '#/queues/<client>/<queue>/<task>' drill-down. */
  task?: string
  /** '#/rooms/<name>' selection. */
  room?: string
  /** '#/spool/<id>' — a staged entry's detail; stays under the
   *  `tasks` page (spool and ledger share it). */
  spool?: string
}

export function parseHash(hash: string): Route {
  const parts = hash.replace(/^#\/?/, '').split('/').filter(Boolean).map(decodeURIComponent)
  switch (parts[0]) {
    case 'projects':
      return { page: 'projects' }
    case 'queues':
      return { page: 'queues', client: parts[1], queue: parts[2], task: parts[3] }
    case 'tasks':
      return { page: 'tasks' }
    case 'spool':
      return { page: 'tasks', spool: parts[1] }
    case 'rooms':
      return { page: 'rooms', room: parts[1] }
    default:
      return { page: 'machines' }
  }
}

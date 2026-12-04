// Talks to the Pocket Manager exe that serves this page.
//
// Commands go over `POST /api/invoke/<name>`; events go both ways over a
// WebSocket at `/api/ws`. Every request carries the per-run token the exe put
// in the start-up URL (`#token=...`), which stops other web pages on this
// computer from talking to it.

const TOKEN_KEY = "pocket-manager-token"

const readToken = (): string => {
  const match = window.location.hash.match(/token=([0-9a-f]+)/)
  if (match) {
    try {
      sessionStorage.setItem(TOKEN_KEY, match[1])
    } catch {
      // storage unavailable; keep the token in memory only
    }
    history.replaceState(null, "", window.location.pathname)
    return match[1]
  }
  try {
    return sessionStorage.getItem(TOKEN_KEY) ?? ""
  } catch {
    return ""
  }
}

let token = ""
const getToken = () => {
  if (!token) token = readToken()
  return token
}

export class HostError extends Error {
  payload: unknown
  constructor(payload: unknown) {
    super(typeof payload === "string" ? payload : JSON.stringify(payload))
    this.payload = payload
  }
}

export const apiFetch = (path: string, init: RequestInit = {}) =>
  window.fetch(`/api${path}`, {
    ...init,
    headers: { ...(init.headers ?? {}), "x-bridge-token": getToken() },
  })

type InvokeOverride = (cmd: string, args: Record<string, unknown>) => unknown
let invokeOverride: InvokeOverride | null = null

/** For tests: answer `invoke` calls without a running exe. */
export const mockInvoke = (handler: InvokeOverride | null) => {
  invokeOverride = handler
}

export const invoke = async <T>(
  cmd: string,
  args: Record<string, unknown> = {}
): Promise<T> => {
  if (invokeOverride) return (await invokeOverride(cmd, args)) as T
  const response = await apiFetch(`/invoke/${cmd}`, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify(args),
  })
  if (response.status === 401) {
    connectionLost("token")
    throw new HostError("Pocket Manager was restarted. Reopen it from the exe.")
  }
  const text = await response.text()
  const body = text ? JSON.parse(text) : null
  if (!response.ok) throw body ?? new HostError(`${cmd} failed`)
  return body as T
}

// ---------- events ----------

export type Event<T> = { event: string; id: number; payload: T }
export type EventCallback<T> = (event: Event<T>) => void
export type UnlistenFn = () => void

type Handler = { id: number; once: boolean; cb: EventCallback<unknown> }
const handlers = new Map<string, Handler[]>()
let nextId = 1

const deliver = (event: string, payload: unknown) => {
  const list = handlers.get(event)
  if (!list) return
  for (const h of [...list]) {
    if (h.once) removeHandler(event, h.id)
    try {
      h.cb({ event, id: h.id, payload })
    } catch (err) {
      console.error(`listener for ${event} failed`, err)
    }
  }
}

const removeHandler = (event: string, id: number) => {
  const list = handlers.get(event)
  if (!list) return
  handlers.set(
    event,
    list.filter((h) => h.id !== id)
  )
}

type LostListener = (reason: "token" | "closed") => void
const lostListeners = new Set<LostListener>()
export const onConnectionLost = (l: LostListener) => {
  lostListeners.add(l)
  return () => lostListeners.delete(l)
}
const connectionLost = (reason: "token" | "closed") =>
  lostListeners.forEach((l) => l(reason))

let socket: WebSocket | null = null
let socketReady: Promise<WebSocket> | null = null
let failures = 0

const connect = (): Promise<WebSocket> => {
  if (socketReady) return socketReady
  socketReady = new Promise((resolve) => {
    const proto = window.location.protocol === "https:" ? "wss" : "ws"
    const ws = new WebSocket(
      `${proto}://${window.location.host}/api/ws?token=${getToken()}`
    )
    ws.onopen = () => {
      failures = 0
      socket = ws
      resolve(ws)
    }
    ws.onmessage = (msg) => {
      try {
        const { event, payload } = JSON.parse(msg.data)
        deliver(event, payload)
      } catch (err) {
        console.error("bad event from Pocket Manager", err)
      }
    }
    ws.onclose = () => {
      socket = null
      socketReady = null
      failures += 1
      if (failures > 5) {
        connectionLost("closed")
        return
      }
      window.setTimeout(() => connect(), 500 * failures)
    }
  })
  return socketReady
}

export const listen = async <T>(
  event: string,
  cb: EventCallback<T>
): Promise<UnlistenFn> => {
  connect()
  const id = nextId++
  handlers.set(event, [
    ...(handlers.get(event) ?? []),
    { id, once: false, cb: cb as EventCallback<unknown> },
  ])
  return () => removeHandler(event, id)
}

export const once = async <T>(
  event: string,
  cb: EventCallback<T>
): Promise<UnlistenFn> => {
  connect()
  const id = nextId++
  handlers.set(event, [
    ...(handlers.get(event) ?? []),
    { id, once: true, cb: cb as EventCallback<unknown> },
  ])
  return () => removeHandler(event, id)
}

export const emit = async (event: string, payload?: unknown) => {
  // Like Tauri, an emitted event reaches both the backend and this page.
  deliver(event, payload)
  const ws = socket ?? (await connect())
  ws.send(JSON.stringify({ event, payload: payload ?? null }))
}

// ---------- environment ----------

export type HostEnv = {
  os: string
  sep: string
  version: string
  appDir: string
  dataDir: string
  cacheDir: string
  logDir: string
  startupPocket: string | null
}

let env: HostEnv = {
  os: navigator.userAgent.includes("Windows") ? "windows" : "linux",
  sep: navigator.userAgent.includes("Windows") ? "\\" : "/",
  version: "0.0.0",
  appDir: "",
  dataDir: "",
  cacheDir: "",
  logDir: "",
  startupPocket: null,
}

export const hostEnv = () => env

/** Must finish before the app renders: several helpers are synchronous. */
export const initHost = async () => {
  env = await invoke<HostEnv>("get_app_env")
  connect()
  return env
}

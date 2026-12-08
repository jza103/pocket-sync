import { atom } from "jotai"
import { listen } from "../../host/event"
import {
  invokeTransfersSnapshot,
  TransfersSnapshot,
} from "../../utils/invokes"

const EMPTY: TransfersSnapshot = {
  tasks: [],
  queue: { dir: "", items: [], fileCount: 0, bytes: 0 },
  settings: { destination: "card", queueDir: null, defaultQueueDir: "" },
}

/** Live list of background downloads, kept up to date by the backend. */
export const transfersAtom = atom<TransfersSnapshot>(EMPTY)

transfersAtom.onMount = (set) => {
  let cancelled = false
  let unlisten: (() => void) | null = null
  invokeTransfersSnapshot()
    .then((s) => !cancelled && set(s))
    .catch(() => {})
  listen<TransfersSnapshot>("transfers::changed", ({ payload }) => {
    if (!cancelled) set(payload)
  }).then((u) => {
    if (cancelled) u()
    else unlisten = u
  })
  return () => {
    cancelled = true
    unlisten?.()
  }
}

export const activeTransfersAtom = atom((get) =>
  get(transfersAtom).tasks.filter(
    (t) => t.status === "waiting" || t.status === "running"
  )
)

export const TransferForCoreAtom = (coreId: string) =>
  atom((get) => {
    const tasks = get(transfersAtom).tasks.filter((t) => t.coreId === coreId)
    return (
      tasks.find((t) => t.status === "running") ??
      tasks.find((t) => t.status === "waiting") ??
      tasks[tasks.length - 1] ??
      null
    )
  })

import { invoke } from "./transport"

export const openPath = (path: string) => invoke<void>("open_path", { path })

export const openUrl = (url: string) => {
  // A plain new tab works in every browser and needs no round trip.
  const w = window.open(url, "_blank", "noopener")
  if (!w) return invoke<void>("open_url", { url })
  return Promise.resolve()
}

/** Tauri's shell `open`: a link or a folder/file on disk. */
export const open = (target: string) =>
  /^https?:\/\//.test(target) ? openUrl(target) : openPath(target)

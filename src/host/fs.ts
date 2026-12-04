import { invoke } from "./transport"

// Only the pieces of Tauri's fs plugin the app used: its own settings files
// (now stored in data/settings next to the exe) and reading a file the user
// picked in a dialog.

export enum BaseDirectory {
  AppLocalData = 1,
}

type Opts = { baseDir?: BaseDirectory }

const settingsName = (path: string) => path.replace(/[\\/]/g, "_")

export const exists = async (path: string, _opts?: Opts) =>
  (await invoke<string | null>("app_storage_read", {
    name: settingsName(path),
  })) !== null

export const readTextFile = async (path: string, _opts?: Opts) => {
  const text = await invoke<string | null>("app_storage_read", {
    name: settingsName(path),
  })
  if (text === null) throw new Error(`${path} not found`)
  return text
}

export const writeTextFile = async (path: string, contents: string, _opts?: Opts) =>
  invoke<void>("app_storage_write", { name: settingsName(path), contents })

export const readFile = async (path: string) =>
  new Uint8Array(await invoke<number[]>("read_external_file", { path }))

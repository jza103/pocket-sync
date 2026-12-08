import { invoke } from "./transport"

// File dialogs are real Windows dialogs opened by the exe. Message boxes use
// the browser's own.

export type DialogFilter = { name: string; extensions: string[] }
export type OpenDialogOptions = {
  directory?: boolean
  multiple?: boolean
  title?: string
  defaultPath?: string
  filters?: DialogFilter[]
}
export type SaveDialogOptions = Omit<OpenDialogOptions, "directory" | "multiple">

type MessageOptions =
  | string
  | { title?: string; kind?: string; okLabel?: string; cancelLabel?: string }

const noNativeDialog = (err: unknown) => err === "NO_NATIVE_DIALOG"

export async function open(
  options: OpenDialogOptions & { multiple: true }
): Promise<string[] | null>
export async function open(options?: OpenDialogOptions): Promise<string | null>
export async function open(
  options: OpenDialogOptions = {}
): Promise<string | string[] | null> {
  try {
    return await invoke<string | string[] | null>("dialog_open", { options })
  } catch (err) {
    if (!noNativeDialog(err)) throw err
    const typed = window.prompt(
      options.title ??
        (options.directory ? "Type the folder path" : "Type the file path"),
      options.defaultPath ?? ""
    )
    if (!typed) return null
    return options.multiple ? [typed] : typed
  }
}

export const save = async (options: SaveDialogOptions = {}) => {
  try {
    return await invoke<string | null>("dialog_save", { options })
  } catch (err) {
    if (!noNativeDialog(err)) throw err
    return window.prompt(options.title ?? "Save as", options.defaultPath ?? "")
  }
}

export const confirm = async (text: string, _opts?: MessageOptions) =>
  window.confirm(text)

export const ask = async (text: string, _opts?: MessageOptions) =>
  window.confirm(text)

export const message = async (text: string, _opts?: MessageOptions) =>
  window.alert(text)

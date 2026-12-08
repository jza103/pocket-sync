import { hostEnv } from "./transport"

export const sep = () => hostEnv().sep
export const appCacheDir = async () => hostEnv().cacheDir
export const appLogDir = async () => hostEnv().logDir
export const appDataDir = async () => hostEnv().dataDir
/** There's no home folder to speak of in a portable app; use the app's folder. */
export const homeDir = async () => hostEnv().appDir

export const join = async (...parts: string[]) =>
  parts
    .filter((p) => p !== "")
    .join(sep())
    .replace(/[\\/]+/g, sep())

export const basename = async (p: string) =>
  p.split(/[\\/]/).filter(Boolean).pop() ?? ""

export const dirname = async (p: string) => {
  const parts = p.split(/[\\/]/)
  parts.pop()
  return parts.join(sep())
}

export const path = { sep, appCacheDir, appLogDir, appDataDir, homeDir, join, basename, dirname }

import { useCallback, useState } from "react"

/** Opens the uninstall dialog for a core (see components/uninstall). */
export const useUninstallCore = () => {
  const [uninstalling, setUninstalling] = useState<string | null>(null)
  const uninstall = useCallback((coreName: string) => setUninstalling(coreName), [])
  const close = useCallback(() => setUninstalling(null), [])
  return { uninstall, uninstalling, close }
}

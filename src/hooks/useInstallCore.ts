import { useCallback } from "react"
import { useAtomCallback } from "jotai/utils"
import {
  githubTokenAtom,
  keepPlatformDataAtom,
  turboDownloadsAtom,
} from "../jotai/settings/atoms"
import { PocketSyncConfigSelector } from "../jotai/config/selectors"
import { coresListSelector } from "../jotai/selectors"
import { coreInventoryAtom } from "../jotai/inventory/atoms"
import {
  DataSlotFile,
} from "../types"
import {
  invokeTransfersAddCore,
  invokeTransfersAddRequiredFiles,
  RequiredFilesOptions,
  TransferDestination,
} from "../utils/invokes"

/**
 * Installs or updates a core in the background (see the Downloads view).
 * Required files come along when an archive is set in Settings.
 */
export const useInstallCore = () => {
  const installCore = useAtomCallback(
    useCallback(
      async (
        get,
        _set,
        coreName: string,
        zipUrl?: string,
        destination?: TransferDestination
      ) => {
        const [installed, inventory, token, keep, required] =
          await Promise.all([
            get(coresListSelector),
            get(coreInventoryAtom),
            get(githubTokenAtom),
            get(keepPlatformDataAtom),
            requiredOptions(get),
          ])
        const item = inventory.cores.data.find((i) => i.id === coreName)
        const url = zipUrl ?? item?.releases[0]?.download_url
        if (!url) throw new Error(`No download for ${coreName}`)
        const release =
          item?.releases.find((r) => r.download_url === url) ??
          item?.releases[0]
        const version = release?.core.metadata.version
        const update = installed.includes(coreName)
        await invokeTransfersAddCore({
          coreId: coreName,
          label: version ? `${coreName} ${version}` : coreName,
          url,
          update,
          retainPlatformFiles: update && keep.enabled,
          githubToken: token.value,
          required,
          destination,
        })
      },
      []
    )
  )

  return { installCore }
}

// eslint-disable-next-line @typescript-eslint/no-explicit-any
const requiredOptions = async (get: any): Promise<RequiredFilesOptions | null> => {
  const config = await get(PocketSyncConfigSelector)
  const turbo = await get(turboDownloadsAtom)
  if (!config.archive_url) return null
  return {
    archiveUrl: config.archive_url,
    includeAlts: !config.skipAlternateAssets,
    turbo: turbo.enabled,
  }
}

/** Downloads a core's required files in the background. */
export const useQueueRequiredFiles = () =>
  useAtomCallback(
    useCallback(
      async (
        get,
        _set,
        coreName: string,
        files: DataSlotFile[],
        otherArchiveUrl?: string
      ) => {
        const opts = await requiredOptions(get)
        const archiveUrl = otherArchiveUrl ?? opts?.archiveUrl
        if (!archiveUrl) throw new Error("No archive set in Settings")
        await invokeTransfersAddRequiredFiles({
          coreId: coreName,
          label: `${files.length} required file${files.length === 1 ? "" : "s"} for ${coreName}`,
          files,
          archiveUrl,
          turbo: opts?.turbo ?? false,
        })
      },
      []
    )
  )

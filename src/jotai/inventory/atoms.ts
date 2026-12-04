import { atom } from "jotai"
import {
  InventoryItem,
  InventoryJSON,
  InventoryPlatformsJSON,
} from "../../types"
import { invoke } from "../../host/core"
import { githubTokenAtom } from "../settings/atoms"
import { atomWithRefresh } from "jotai/utils"
import { withAtomEffect } from "jotai-effect"
import { startTransition } from "react"

const INTERVAL_MINS = 2.5

const INVENTORY_API =
  "https://openfpga-library.github.io/analogue-pocket/api/v3/cores.json"

const INVENTORY_PLATFORMS_API =
  "https://openfpga-library.github.io/analogue-pocket/api/v3/platforms.json"

export type CustomSourceError = { source: string; message: string }

type ResolvedCustomSources = {
  cores: InventoryItem[]
  platforms: InventoryPlatformsJSON["data"]
  errors: CustomSourceError[]
}

/** Bumped when the user adds or removes a core source. */
export const customSourcesRevisionAtom = atom(0)

const getLibraryInventory = async () => {
  try {
    const [coresResponse, platformsResponse] = await Promise.all([
      fetch(INVENTORY_API + `?cache_bust=${Date.now()}`),
      fetch(INVENTORY_PLATFORMS_API + `?cache_bust=${Date.now()}`),
    ])

    const [cores, platforms] = (await Promise.all([
      coresResponse.json(),
      platformsResponse.json(),
    ])) as [InventoryJSON, InventoryPlatformsJSON]
    return { cores, platforms, error: null }
  } catch (err) {
    return {
      cores: { data: [] } as InventoryJSON,
      platforms: { data: [] } as InventoryPlatformsJSON,
      error: String(err),
    }
  }
}

const getCustomSources = async (
  githubToken: string | null,
  force: boolean
): Promise<ResolvedCustomSources> => {
  try {
    return await invoke<ResolvedCustomSources>("resolve_custom_sources", {
      githubToken,
      force,
    })
  } catch (err) {
    return {
      cores: [],
      platforms: [],
      errors: [{ source: "custom sources", message: String(err) }],
    }
  }
}

const getInventoryInfo = async (githubToken: string | null, force: boolean) => {
  const [library, custom] = await Promise.all([
    getLibraryInventory(),
    getCustomSources(githubToken, force),
  ])

  // Cores from the user's own sources replace Library entries with the same id.
  const customIds = new Set(custom.cores.map((c) => c.id))
  const cores: InventoryJSON = {
    ...library.cores,
    data: [
      ...library.cores.data.filter((core) => !customIds.has(core.id)),
      ...custom.cores,
    ],
  }

  const platformIds = new Set(library.platforms.data.map((p) => p.id))
  const platforms: InventoryPlatformsJSON = {
    ...library.platforms,
    data: [
      ...library.platforms.data,
      ...custom.platforms.filter((p) => !platformIds.has(p.id)),
    ],
  }

  // the Library will, occasionally, return a core with 0 releases,
  // since nothing can be done with these just ignore them completely
  cores.data = cores.data.filter((core) => core.releases.length > 0)

  return {
    cores,
    platforms,
    libraryError: library.error,
    customSourceErrors: custom.errors,
  }
}

let lastRevision = -1

const coreInventoryAtomBase = atomWithRefresh(async (get) => {
  const revision = get(customSourcesRevisionAtom)
  const force = revision !== lastRevision && lastRevision !== -1
  lastRevision = revision
  const token = await get(githubTokenAtom)
  return await getInventoryInfo(token.value, force)
})

export const coreInventoryAtom = withAtomEffect(
  coreInventoryAtomBase,
  (_get, set) => {
    const interval = setInterval(
      () => {
        startTransition(() => set(coreInventoryAtomBase))
      },
      INTERVAL_MINS * 60 * 1000
    )
    return () => clearInterval(interval)
  }
)

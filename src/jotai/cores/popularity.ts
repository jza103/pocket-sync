import { atom } from "jotai"
import { unwrap } from "jotai/utils"
import { coreInventoryAtom } from "../inventory/atoms"
import { githubTokenAtom } from "../settings/atoms"
import { invokeCorePopularity, Popularity } from "../../utils/invokes"
import { InventoryItem } from "../../types"

export const mainPlatformOf = (item: InventoryItem) =>
  item.releases[0]?.core.metadata.platform_ids[0] ?? ""

export const repoOf = (item: InventoryItem) =>
  item.repository?.platform === "github"
    ? `${item.repository.owner}/${item.repository.name}`
    : null

/** platform id -> ids of every known core for it (installed or not). */
export const platformGroupsAtom = atom(async (get) => {
  const inv = await get(coreInventoryAtom)
  const groups = new Map<string, InventoryItem[]>()
  for (const item of inv.cores.data) {
    const p = mainPlatformOf(item)
    if (!p) continue
    groups.set(p, [...(groups.get(p) ?? []), item])
  }
  return groups
})

/** platform id -> display name, e.g. gbc -> "Game Boy Color". */
export const platformNamesAtom = atom(async (get) => {
  const inv = await get(coreInventoryAtom)
  return new Map(inv.platforms.data.map((p) => [p.id, p.name]))
})

const popularityBaseAtom = atom<Promise<Popularity>>(async (get) => {
  const groups = await get(platformGroupsAtom)
  const token = await get(githubTokenAtom)
  // Only systems with a choice of cores need ranking.
  const repos = new Set<string>()
  for (const items of groups.values()) {
    if (items.length < 2) continue
    for (const i of items) {
      const r = repoOf(i)
      if (r) repos.add(r)
    }
  }
  try {
    return await invokeCorePopularity(Array.from(repos), token.value)
  } catch {
    return { counts: {}, unchecked: [], warning: null }
  }
})

const EMPTY: Popularity = { counts: {}, unchecked: [], warning: null }

/** Download counts; empty while loading so nothing waits on GitHub. */
export const popularityAtom = unwrap(popularityBaseAtom, (prev) => prev ?? EMPTY)

export type CoreRank = { rank: number; of: number; downloads: number }

/** Rank of each core among the cores for the same system, by downloads. */
export const coreRanksAtom = atom(async (get) => {
  const groups = await get(platformGroupsAtom)
  const { counts } = get(popularityAtom)
  const lower = new Map(
    Object.entries(counts).map(([k, v]) => [k.toLowerCase(), v])
  )
  const ranks = new Map<string, CoreRank>()
  for (const items of groups.values()) {
    if (items.length < 2) continue
    const withCounts = items
      .map((i) => ({ id: i.id, n: lower.get(repoOf(i)?.toLowerCase() ?? "") }))
      .filter((x): x is { id: string; n: number } => x.n !== undefined)
      .sort((a, b) => b.n - a.n)
    withCounts.forEach((x, idx) =>
      ranks.set(x.id, { rank: idx + 1, of: items.length, downloads: x.n })
    )
  }
  return ranks
})

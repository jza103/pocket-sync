import { atom } from "jotai"

export const VIEWS_LIST = [
  "Pocket Sync",
  "Games",
  "Cores",
  "Update",
  "Screenshots",
  "Saves",
  "Save States",
  "Platforms",
  "Palettes",
  "Firmware",
  "Fetch",
  "Core Sources",
  "Clean Up",
  "Downloads",
  "Settings",
] as const

/** How the sidebar groups the views (labels are i18n keys in `layout`). */
export const VIEW_GROUPS: {
  label: string | null
  views: (typeof VIEWS_LIST)[number][]
}[] = [
  { label: null, views: ["Pocket Sync", "Downloads"] },
  { label: "group_cores", views: ["Update", "Cores", "Core Sources"] },
  {
    label: "group_card",
    views: ["Games", "Saves", "Save States", "Screenshots", "Platforms", "Palettes"],
  },
  { label: "group_maintenance", views: ["Firmware", "Fetch", "Clean Up"] },
  { label: null, views: ["Settings"] },
]

type ALL_VIEWS = (typeof VIEWS_LIST)[number]
type VIEWS_WITH_SELECTION = "Cores" | "Screenshots" | "Platforms"

type ViewAndSubview =
  | {
      view: Omit<ALL_VIEWS, VIEWS_WITH_SELECTION>
      selected: null
    }
  | {
      view: VIEWS_WITH_SELECTION
      selected: string | null
    }

export const currentViewAtom = atom<ViewAndSubview>({
  view: "Pocket Sync",
  selected: null,
})

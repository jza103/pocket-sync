import {
  startTransition,
  Suspense,
  useCallback,
  useMemo,
  useState,
} from "react"
import { useSaveScroll } from "../../hooks/useSaveScroll"
import { coreInventoryAtom } from "../../jotai/inventory/atoms"
import { cateogryListselector } from "../../jotai/inventory/selectors"
import { coresListSelector } from "../../jotai/selectors"
import { selectedSubviewSelector } from "../../jotai/view/selectors"
import { Controls } from "../controls"
import { Grid } from "../grid"
import { Loader } from "../loader"
import { SearchContextProvider } from "../search/context"
import { Tip } from "../tip"
import { CoreInfo } from "./info"
import { CoreItem, NotInstalledCoreItem } from "./item"
import { useTranslation } from "react-i18next"
import { ControlsCheckbox } from "../controls/inputs/checkbox"
import { ControlsGroup } from "../controls/inputs/group"
import { ControlsSelect } from "../controls/inputs/select"
import { ControlsSearch } from "../controls/inputs/search"
import { InventoryItem, SortMode } from "../../types"
import {
  categoryFilterOptionAtom,
  sortingOptionAtom,
} from "../../jotai/cores/atoms"
import { useAtom, useAtomValue } from "jotai"
import {
  coreRanksAtom,
  mainPlatformOf,
  platformNamesAtom,
} from "../../jotai/cores/popularity"
import { useSmoothedAtomValue } from "../../utils/jotai"

export const Cores = () => {
  const [selectedCore, setSelectedCore] = useAtom(selectedSubviewSelector)
  const { pushScroll, popScroll } = useSaveScroll()
  const [searchQuery, setSearchQuery] = useState<string>("")
  const [onlyUpdates, setOnlyUpdates] = useState(false)
  const [onlySaveStates, setOnlySaveStates] = useState(false)
  const [filterCategory, setFilterCategory] = useAtom(categoryFilterOptionAtom)
  const { t } = useTranslation("cores")
  const [updateAllOpen, setUpdateAllOpen] = useState(false)
  const [sortMode, setSortMode] = useAtom(sortingOptionAtom)

  const closeUpdateAllCallback = useCallback(
    () => setUpdateAllOpen(false),
    [setUpdateAllOpen]
  )

  if (selectedCore) {
    return (
      <CoreInfo
        coreName={selectedCore}
        onBack={() => {
          setSelectedCore(null)
          popScroll()
        }}
      />
    )
  }

  return (
    <div>
      <Controls>
        <ControlsSearch
          value={searchQuery}
          onChange={setSearchQuery}
          placeholder={t("controls.search")}
        />

        <SortModeOption sortMode={sortMode} setSortMode={setSortMode} />

        <ControlsGroup title={t("controls.filters_group")}>
          <ControlsCheckbox checked={onlyUpdates} onChange={setOnlyUpdates}>
            {t("controls.updatable")}
          </ControlsCheckbox>
          <ControlsCheckbox
            checked={onlySaveStates}
            onChange={setOnlySaveStates}
          >
            {t("controls.save_states")}
          </ControlsCheckbox>

          <Suspense
            fallback={
              <label className="controls__item controls__select">
                {t("controls.category")}
              </label>
            }
          >
            <CategoryFilter
              filterCategory={filterCategory}
              setFilterCategory={setFilterCategory}
            />
          </Suspense>
        </ControlsGroup>
      </Controls>

      <SearchContextProvider
        query={searchQuery}
        other={{ onlyUpdates, onlySaveStates, category: filterCategory }}
      >
        <Suspense fallback={<Loader />}>
          <CoreList
            sortMode={sortMode}
            onSelect={(core) => {
              pushScroll()
              startTransition(() => setSelectedCore(core))
            }}
          />
        </Suspense>
      </SearchContextProvider>

      <Tip>{t("install_tip")}</Tip>
    </div>
  )
}

const CoreList = ({
  onSelect,
  sortMode,
}: {
  sortMode: SortMode
  onSelect: (coreid: string) => void
}) => {
  const { t } = useTranslation("cores")
  const coresList = useAtomValue(coresListSelector)
  const coreInventory = useSmoothedAtomValue(coreInventoryAtom)

  const names = useAtomValue(platformNamesAtom)
  const ranks = useAtomValue(coreRanksAtom)
  const byId = useMemo(
    () => new Map(coreInventory.cores.data.map((i) => [i.id, i])),
    [coreInventory.cores.data]
  )

  const compare = useCallback(
    (a: string, b: string) => {
      const ia = byId.get(a)
      const ib = byId.get(b)
      const coreName = (id: string) => {
        const [author, core] = id.split(".")
        return `${core}.${author}`.toLowerCase()
      }
      const downloads = (id: string) => ranks.get(id)?.downloads ?? -1
      const system = (id: string, i?: InventoryItem) => {
        const p = i ? mainPlatformOf(i) : id.split(".")[1] ?? id
        return (names.get(p) ?? p).toLowerCase()
      }
      switch (sortMode) {
        case "last_update": {
          const da = ia ? Date.parse(ia.releases[0].core.metadata.date_release) : 0
          const db = ib ? Date.parse(ib.releases[0].core.metadata.date_release) : 0
          return db - da
        }
        case "popular":
          return downloads(b) - downloads(a) || coreName(a).localeCompare(coreName(b))
        case "name":
          return coreName(a).localeCompare(coreName(b))
        case "system":
        default:
          return (
            system(a, ia).localeCompare(system(b, ib)) ||
            downloads(b) - downloads(a) ||
            coreName(a).localeCompare(coreName(b))
          )
      }
    },
    [byId, names, ranks, sortMode]
  )

  const notInstalledCores = useMemo(
    () =>
      coreInventory.cores.data
        .filter(({ id }) => !coresList.includes(id))
        .sort((a, b) => compare(a.id, b.id)),
    [coreInventory.cores.data, coresList, compare]
  )

  const sortedList = useMemo(
    () => [...coresList].sort(compare),
    [coresList, compare]
  )

  return (
    <>
      <h2>{t("installed", { count: sortedList.length })}</h2>
      <Grid placeholderItemHeight={160}>
        {sortedList.map((core) => (
          <Suspense
            fallback={<Loader title={core} height={160} key={core} />}
            key={core}
          >
            <CoreItem coreName={core} onClick={() => onSelect(core)} />
          </Suspense>
        ))}
      </Grid>

      <h2>{t("not_installed", { count: notInstalledCores.length })}</h2>
      <Grid placeholderItemHeight={160}>
        {notInstalledCores.map((item) => (
          <Suspense
            fallback={<Loader title={item.id} height={160} key={item.id} />}
            key={item.id}
          >
            <NotInstalledCoreItem
              inventoryItem={item}
              onClick={() => onSelect(item.id)}
            />
          </Suspense>
        ))}
      </Grid>
    </>
  )
}

const CategoryFilter = ({
  filterCategory,
  setFilterCategory,
}: {
  filterCategory: string
  setFilterCategory: (fc: string) => void
}) => {
  const categoryList = useAtomValue(cateogryListselector)

  const { t } = useTranslation("cores")
  return (
    <ControlsSelect
      options={categoryList}
      selected={filterCategory}
      onChange={setFilterCategory}
    >
      {t("controls.category")}
    </ControlsSelect>
  )
}

const SortModeOption = ({
  sortMode,
  setSortMode,
}: {
  sortMode: SortMode
  setSortMode: (sm: SortMode) => void
}) => {
  const { t } = useTranslation("cores")
  return (
    <ControlsSelect
      options={["system", "popular", "name", "last_update"]}
      selected={sortMode}
      onChange={setSortMode}
      i18nPrefix="cores:controls.sort_options"
    >
      {t("controls.sort")}
    </ControlsSelect>
  )
}

import { atom, useAtom, useAtomValue, useSetAtom } from "jotai"
import { useTranslation } from "react-i18next"
import {
  CoreInfoSelectorFamily,
  CoreMainPlatformIdSelectorFamily,
  coresListSelector,
} from "../../jotai/selectors"
import {
  inventoryAuthorListAtom,
  inventoryCategoryListAtom,
  inventoryCoreListAtom,
} from "../../jotai/inventory/selectors"
import {
  createContext,
  Ref,
  Suspense,
  use,
  useCallback,
  useDeferredValue,
  useEffect,
  useMemo,
  useRef,
  useState,
  RefObject,
  useEffectEvent,
} from "react"
import { installedCoresWithUpdatesSelector } from "../../jotai/cores/selectors"
import { PlatformImage } from "../cores/platformImage"
import { coreInventoryAtom } from "../../jotai/inventory/atoms"
import { KeyIcon } from "../cores/icons/keyIcon"
import { aiCheckAtom } from "../../jotai/cores/atoms"
import { Controls } from "../controls"
import { ControlsPopoverButton } from "../controls/inputs/popoverButton"
import { MainPlatformForCoreSelectorFamily } from "../../jotai/platforms/selectors"
import "./index.css"
import { PocketSyncConfigSelector } from "../../jotai/config/selectors"
import { confirm } from "../../host/dialog"
import { useInstallCore } from "../../hooks/useInstallCore"
import { RankBadge, SaveStatesBadge } from "../cores/item"
import {
  coreRanksAtom,
  mainPlatformOf,
  platformNamesAtom,
} from "../../jotai/cores/popularity"
import { OnlyLoadsWhenShown } from "../../utils/onlyLoadsWhenShown"
import { InstalledCoreImage, NotInstalledCoreImage } from "./shared"
import {
  updateFilterDefaultsAtom,
  UpdateFilterOptions,
} from "../../jotai/update/atom"
import { OtherFilterType, UpdateControls } from "./controls"
import { currentViewAtom } from "../../jotai/view/atoms"

/** Cores ticked on the Update page. Updates start ticked, installs don't. */
const selectedCoresAtom = atom<Set<string>>(new Set<string>())
const untickedUpdatesAtom = atom<Set<string>>(new Set<string>())

const useToggle = (coreName: string, isUpdate: boolean) => {
  const [selected, setSelected] = useAtom(selectedCoresAtom)
  const [unticked, setUnticked] = useAtom(untickedUpdatesAtom)
  const checked = isUpdate ? !unticked.has(coreName) : selected.has(coreName)
  const toggle = () => {
    if (isUpdate) {
      const n = new Set(unticked)
      if (n.has(coreName)) n.delete(coreName)
      else n.add(coreName)
      setUnticked(n)
    } else {
      const n = new Set(selected)
      if (n.has(coreName)) n.delete(coreName)
      else n.add(coreName)
      setSelected(n)
    }
  }
  return { checked, toggle }
}

const RowCheckbox = ({
  coreName,
  isUpdate,
}: {
  coreName: string
  isUpdate: boolean
}) => {
  const { checked, toggle } = useToggle(coreName, isUpdate)
  const { t } = useTranslation("update")
  return (
    <input
      type="checkbox"
      className="update__check"
      checked={checked}
      aria-label={t("select_core", { core: coreName })}
      onClick={(e) => e.stopPropagation()}
      onChange={toggle}
    />
  )
}

export const Update = () => {
  const [updateFilterDefaultsOptions, setUpdateFilterDefaultsOptions] = useAtom(
    updateFilterDefaultsAtom
  )
  const authorList = useAtomValue(inventoryAuthorListAtom)
  const [hiddenAuthorList, setHiddenAuthorList] = useState<string[]>(
    updateFilterDefaultsOptions.authorFilters
  )
  const categoryList = useAtomValue(inventoryCategoryListAtom)
  const [hiddenCategoryList, setHiddenCategoryList] = useState<string[]>(
    updateFilterDefaultsOptions.categoryFilters
  )
  const [aiNess, setAiNess] = useState(updateFilterDefaultsOptions.aiNessFilter)
  const [otherFilters, setOtherFilters] = useState<OtherFilterType[]>(
    updateFilterDefaultsOptions.otherFilters
  )

  const setViewAndSubview = useSetAtom(currentViewAtom)
  const showingModal = false

  const contextValue = useMemo(
    () => ({
      authorFilters: hiddenAuthorList,
      aiNessFilter: aiNess,
      categoryFilters: hiddenCategoryList,
      otherFilters: otherFilters,
    }),
    [hiddenAuthorList, hiddenCategoryList, aiNess, otherFilters]
  )

  const updateDefaultFilters = useEffectEvent(() => {
    setUpdateFilterDefaultsOptions(contextValue)
  })

  useEffect(() => () => updateDefaultFilters(), [])

  const deferedContextValue = useDeferredValue(contextValue)
  const [listRef, setListRef] = useState<HTMLDivElement | null>(null)

  return (
    <div className="update">
      <UpdateControls
        authorList={authorList}
        hiddenAuthorList={hiddenAuthorList}
        setHiddenAuthorList={setHiddenAuthorList}
        categoryList={categoryList}
        hiddenCategoryList={hiddenCategoryList}
        setHiddenCategoryList={setHiddenCategoryList}
        aiNess={aiNess}
        setAiNess={setAiNess}
        otherFilters={otherFilters}
        setOtherFilters={setOtherFilters}
      />
      {!showingModal && (
        <Suspense>
          <UpdateFilterContext value={deferedContextValue}>
            <Overview />
            <CoreList ref={setListRef} />
          </UpdateFilterContext>
        </Suspense>
      )}

      <UpdateOptions
        listElement={listRef}
        onStart={() =>
          setViewAndSubview({ view: "Downloads", selected: null })
        }
      />
    </div>
  )
}

type UpdateOptionsProps = {
  onStart: () => void
  listElement: HTMLDivElement | null
}

const UpdateOptions = ({ onStart, listElement }: UpdateOptionsProps) => {
  const { t } = useTranslation("update")
  const [visible, setVisible] = useState<{
    install: string[]
    update: string[]
  }>({ install: [], update: [] })
  const [selected, setSelected] = useAtom(selectedCoresAtom)
  const [unticked, setUnticked] = useAtom(untickedUpdatesAtom)

  const config = useAtomValue(PocketSyncConfigSelector)
  const { installCore } = useInstallCore()

  // Only act on rows that are shown with the current filters.
  const toUpdate = visible.update.filter((c) => !unticked.has(c))
  const toInstall = visible.install.filter((c) => selected.has(c))

  const startCallback = useCallback(async () => {
    if (config.archive_url === "" || config.archive_url === null) {
      const confirmNoArchiveUrl = await confirm(
        t("no_archive_url_warning.text"),
        {
          title: t("no_archive_url_warning.title"),
          kind: "warning",
        }
      )
      if (!confirmNoArchiveUrl) return
    }

    // Each core becomes its own background download (see Downloads).
    for (const core of [...toUpdate, ...toInstall]) {
      await installCore(core)
    }
    setSelected(new Set())
    onStart()
  }, [config, toUpdate, toInstall, installCore])

  // Rows hide themselves when filtered out, so read what's shown from the list.
  useEffect(() => {
    const read = () => {
      const list = listElement
      setVisible({
        install: Array.from(list?.children ?? [])
          .filter((i) => (i as HTMLElement).dataset.installtype === "install")
          .map((i) => (i as HTMLElement).dataset.corename ?? ""),
        update: Array.from(list?.children ?? [])
          .filter((i) => (i as HTMLElement).dataset.installtype === "update")
          .map((i) => (i as HTMLElement).dataset.corename ?? ""),
      })
    }

    read()
    const o = new MutationObserver(read)
    const list = listElement
    if (!list) return
    o.observe(list, { childList: true })

    return () => {
      o.disconnect()
    }
  }, [setVisible, listElement])

  const nothing = toUpdate.length + toInstall.length === 0

  return (
    <div className="update__action-buttons">
      <div className="update__selection">
        {visible.update.length > 0 && (
          <button
            onClick={() =>
              setUnticked(
                toUpdate.length === visible.update.length
                  ? new Set(visible.update)
                  : new Set()
              )
            }
          >
            {toUpdate.length === visible.update.length
              ? t("untick_updates")
              : t("tick_updates")}
          </button>
        )}
        {toInstall.length > 0 && (
          <button onClick={() => setSelected(new Set())}>
            {t("clear_installs")}
          </button>
        )}
        <span className="update__selection-count">{t("selection_tip")}</span>
      </div>
      <button
        className="button--primary"
        disabled={nothing}
        onClick={startCallback}
      >
        {toUpdate.length && toInstall.length
          ? t("start_both", { u: toUpdate.length, i: toInstall.length })
          : toUpdate.length
          ? t("start_update", { count: toUpdate.length })
          : toInstall.length
          ? t("start_install", { count: toInstall.length })
          : t("start_none")}
      </button>
    </div>
  )
}

const UpdateFilterContext = createContext<UpdateFilterOptions>({
  authorFilters: [],
  aiNessFilter: 1,
  categoryFilters: [],
  otherFilters: [],
})

const Overview = () => {
  const { t } = useTranslation("update")
  const coresList = useAtomValue(coresListSelector)
  const inventoryCoreList = useAtomValue(inventoryCoreListAtom)
  const installedCoresWithUpdates = useAtomValue(
    installedCoresWithUpdatesSelector
  )
  const config = useAtomValue(PocketSyncConfigSelector)

  const notInstalledList = useMemo(() => {
    const hiddenItems = config.hidden_cores ?? []
    const installedAndHidden = new Set([...coresList, ...hiddenItems])
    const inventory = new Set(inventoryCoreList)

    return Array.from(inventory.difference(installedAndHidden))
  }, [coresList, inventoryCoreList, config])

  return (
    <div className="update__overview">
      {t("overview", {
        install_count: coresList.length,
        update_count: installedCoresWithUpdates.length,
        not_installed_count: notInstalledList.length,
      })}
    </div>
  )
}

const CoreList = ({ ref }: { ref: Ref<HTMLDivElement> }) => {
  const coresList = useAtomValue(coresListSelector)
  const inventoryCoreList = useAtomValue(inventoryCoreListAtom)
  const installedCoresWithUpdates = useAtomValue(
    installedCoresWithUpdatesSelector
  )

  const coreInventory = useAtomValue(coreInventoryAtom)
  const names = useAtomValue(platformNamesAtom)
  const ranks = useAtomValue(coreRanksAtom)

  // Grouped by system, most downloaded first, so alternatives sit together.
  const notInstalledList = useMemo(() => {
    const installed = new Set(coresList)
    const inventory = new Set(inventoryCoreList)
    const byId = new Map(coreInventory.cores.data.map((i) => [i.id, i]))
    const system = (id: string) => {
      const item = byId.get(id)
      const p = item ? mainPlatformOf(item) : id
      return (names.get(p) ?? p).toLowerCase()
    }
    return Array.from(inventory.difference(installed)).sort(
      (a, b) =>
        system(a).localeCompare(system(b)) ||
        (ranks.get(b)?.downloads ?? -1) - (ranks.get(a)?.downloads ?? -1) ||
        a.localeCompare(b)
    )
  }, [coresList, inventoryCoreList, coreInventory, names, ranks])

  return (
    <div className="update__list" ref={ref}>
      {installedCoresWithUpdates.map((i) => (
        <Suspense key={i.coreName}>
          <InstalledCoreItem
            coreName={i.coreName}
            installedVersion={i.installedVersion}
            latestVersion={i.latestVersion}
          />
        </Suspense>
      ))}
      {notInstalledList.map((i) => (
        <Suspense key={i}>
          <NotInstalledCoreItem coreName={i} />
        </Suspense>
      ))}
    </div>
  )
}

const InstalledCoreItem = ({
  coreName,
  installedVersion,
  latestVersion,
}: {
  coreName: string
  installedVersion: string
  latestVersion: string
}) => {
  const { t } = useTranslation("update")
  const coreInventory = useAtomValue(coreInventoryAtom)
  const coreInfo = useAtomValue(CoreInfoSelectorFamily(coreName))
  const platformInfo = useAtomValue(MainPlatformForCoreSelectorFamily(coreName))
  const filterContext = use(UpdateFilterContext)
  const setViewAndSubview = useSetAtom(currentViewAtom)

  const { name, authorName, authorImageUrl, lastUpdatedDate, category, sleep } =
    useMemo(() => {
      const foundCore = coreInventory.cores.data.find((c) => c.id === coreName)
      if (!foundCore) throw new Error("huh")
      const [authorName, name] = coreName.split(".")

      return {
        name,
        authorName,
        authorImageUrl: `https://openfpga-library.github.io/analogue-pocket/assets/images/authors/${coreName}.png`,
        lastUpdatedDate: new Date(
          foundCore.releases[0].core.metadata.date_release
        ),
        version: foundCore.releases[0].core.metadata.version,
        category: platformInfo?.platform.category ?? "",
        sleep: foundCore.releases[0].core.framework?.sleep_supported === true,
      }
    }, [coreInfo, platformInfo])

  if (
    filterContext.authorFilters.includes(authorName) ||
    filterContext.categoryFilters.includes(category) ||
    filterContext.otherFilters.includes("update")
  ) {
    return null
  }

  return (
    <div
      className="update__list-item"
      data-corename={coreName}
      data-installtype="update"
      onClick={() => setViewAndSubview({ view: "Cores", selected: coreName })}
    >
      <RowCheckbox coreName={coreName} isUpdate />
      <Suspense>
        <OnlyLoadsWhenShown height={40} className="update__list-item-name">
          <InstalledCoreImage coreName={coreName} />
        </OnlyLoadsWhenShown>
      </Suspense>
      <div className="update__list-item-name">
        {name}
        {sleep && <SaveStatesBadge inline />}
        <Suspense>
          <RankBadge coreId={coreName} inline />
        </Suspense>
      </div>
      <div className="update__list-item-author">
        <img className="update__list-item-author-image" src={authorImageUrl} />
        <div className="update__list-item-author-name">{authorName}</div>
      </div>

      <div className="update__list-item-version">
        <div className="update__list-item-version-old">{installedVersion}</div>
        <ArrowIcon />
        <div className="update__list-item-version-new">{latestVersion}</div>
      </div>
      <div className="update__list-item-date">
        {`${category}, `}
        {t("last_update_date", { date: lastUpdatedDate })}
      </div>
    </div>
  )
}

const NotInstalledCoreItem = ({ coreName }: { coreName: string }) => {
  const { t } = useTranslation("update")
  const coreInventory = useAtomValue(coreInventoryAtom)
  const filterContext = use(UpdateFilterContext)
  const config = useAtomValue(PocketSyncConfigSelector)
  const setViewAndSubview = useSetAtom(currentViewAtom)

  const {
    name,
    authorName,
    authorImageUrl,
    lastUpdatedDate,
    version,
    requiresLicense,
    category,
    sleep,
  } = useMemo(() => {
    const foundCore = coreInventory.cores.data.find((c) => c.id === coreName)
    if (!foundCore) throw new Error("huh")
    const foundMainPlatform = coreInventory.platforms.data.find(
      (p) => p.id === foundCore?.releases[0].core.metadata.platform_ids[0]
    )
    const [authorName, name] = coreName.split(".")

    return {
      name,
      authorName,
      authorImageUrl: `https://openfpga-library.github.io/analogue-pocket/assets/images/authors/${coreName}.png`,
      lastUpdatedDate: new Date(
        foundCore.releases[0].core.metadata.date_release
      ),
      version: foundCore.releases[0].core.metadata.version,
      requiresLicense: foundCore.releases[0].requires_license,
      category: foundMainPlatform?.category || "",
      sleep: foundCore.releases[0].core.framework?.sleep_supported === true,
    }
  }, [coreName])

  const aiCheck = useAtomValue(aiCheckAtom)
  const coreAIScore = useMemo(
    () => aiCheck[coreName]?.overall_score ?? 0,
    [coreName, aiCheck]
  )

  if (
    filterContext.authorFilters.includes(authorName) ||
    filterContext.categoryFilters.includes(category) ||
    (filterContext.otherFilters.includes(
      `requires_${authorName as "jotego" | "coc"}_license`
    ) &&
      requiresLicense) ||
    (filterContext.otherFilters.includes("analogizer") &&
      coreName.endsWith("_Analogizer")) ||
    coreAIScore > filterContext.aiNessFilter ||
    filterContext.otherFilters.includes("install") ||
    config.hidden_cores?.includes(coreName)
  ) {
    return null
  }

  return (
    <div
      className="update__list-item"
      data-corename={coreName}
      data-installtype="install"
      onClick={() => setViewAndSubview({ view: "Cores", selected: coreName })}
    >
      <RowCheckbox coreName={coreName} isUpdate={false} />
      <Suspense>
        <NotInstalledCoreImage coreName={coreName} />
      </Suspense>
      <div className="update__list-item-name">
        {name}
        {sleep && <SaveStatesBadge inline />}
        <Suspense>
          <RankBadge coreId={coreName} inline />
        </Suspense>
      </div>
      <div className="update__list-item-author">
        <img className="update__list-item-author-image" src={authorImageUrl} />
        <div className="update__list-item-author-name">{authorName}</div>
      </div>

      <div className="update__list-item-version">
        <div className="update__list-item-version-new">{version}</div>
      </div>
      <div className="update__list-item-date">
        {`${category}, `}
        {t("last_update_date", { date: lastUpdatedDate })}
      </div>
      {requiresLicense && (
        <div
          className="update__list-item-license"
          title={t("requires_license")}
        >
          <KeyIcon />
        </div>
      )}

      {coreAIScore > 0 && (
        <div className="update__list-item-ai-score">
          {t("ai_score", { score: coreAIScore })}
        </div>
      )}
    </div>
  )
}

const ArrowIcon = () => (
  <svg
    xmlns="http://www.w3.org/2000/svg"
    height="24px"
    viewBox="0 -960 960 960"
    width="24px"
    fill="currentColor"
  >
    <path d="M647-440H160v-80h487L423-744l57-56 320 320-320 320-57-56 224-224Z" />
  </svg>
)

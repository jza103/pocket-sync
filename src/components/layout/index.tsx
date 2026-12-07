import React, {
  Fragment,
  Suspense,
  useCallback,
  useEffect,
  useRef,
  useTransition,
} from "react"

import {
  currentViewAtom,
  VIEW_GROUPS,
  VIEWS_LIST,
} from "../../jotai/view/atoms"
import { About } from "../about"
import { ErrorBoundary } from "../errorBoundary"
import { Loader } from "../loader"
import { AutoBackup } from "../saves/autobackup"
import { ZipInstall } from "../zipInstall"
import { ZipDropTarget } from "../zipInstall/dropTarget"
import "./index.css"
import { useTranslation } from "react-i18next"
import { enableGlobalZipInstallAtom, pocketPathAtom } from "../../jotai/atoms"
import { emit } from "../../host/event"
import { useAtom, useAtomValue } from "jotai"
import { DownloadsBadge, DownloadsStatus } from "../downloads/status"

const Saves = React.lazy(() =>
  import("../saves").then((i) => ({ default: i.Saves }))
)
const Cores = React.lazy(() =>
  import("../cores").then((i) => ({ default: i.Cores }))
)

const Update = React.lazy(() =>
  import("../update").then((i) => ({ default: i.Update }))
)
const Palettes = React.lazy(() =>
  import("../palettes").then((i) => ({ default: i.Palettes }))
)
const Fetch = React.lazy(() =>
  import("../fetch").then((i) => ({ default: i.Fetch }))
)
const Screenshots = React.lazy(() =>
  import("../screenshots").then((i) => ({ default: i.Screenshots }))
)
const Settings = React.lazy(() =>
  import("../settings").then((i) => ({ default: i.Settings }))
)
const Games = React.lazy(() =>
  import("../games").then((i) => ({ default: i.Games }))
)
const SaveStates = React.lazy(() =>
  import("../saveStates").then((i) => ({ default: i.SaveStates }))
)
const Platforms = React.lazy(() =>
  import("../platforms").then((i) => ({ default: i.Platforms }))
)

const Firmware = React.lazy(() =>
  import("../firmware").then((i) => ({ default: i.Firmware }))
)

const CoreSources = React.lazy(() =>
  import("../coreSources").then((i) => ({ default: i.CoreSources }))
)

const Downloads = React.lazy(() =>
  import("../downloads").then((i) => ({ default: i.Downloads }))
)

const CleanUp = React.lazy(() =>
  import("../cleanUp").then((i) => ({ default: i.CleanUp }))
)

export const Layout = () => {
  const [viewAndSubview, setViewAndSubview] = useAtom(currentViewAtom)
  const enableGlobalZipInstall = useAtomValue(enableGlobalZipInstallAtom)
  const { t } = useTranslation("layout")
  const [isPending, startTransition] = useTransition()

  const changeView = useCallback(
    (viewName: (typeof VIEWS_LIST)[number]) => {
      startTransition(() => {
        window.scrollTo({ top: 0 })
        setViewAndSubview({ view: viewName, selected: null })
      })
    },
    [setViewAndSubview]
  )

  const sidebarRef = useRef<HTMLDivElement>(null)
  const layoutRef = useRef<HTMLDivElement>(null)

  useEffect(() => {
    const sidebar = sidebarRef.current
    if (!sidebar) return

    const { width } = sidebar.getBoundingClientRect()

    const layout = layoutRef.current
    if (!layout) return

    layout.style.setProperty("--sidebar-width", `${width}px`)
  }, [])

  const { view } = viewAndSubview

  return (
    <div className="layout" ref={layoutRef}>
      {enableGlobalZipInstall && <ZipInstall />}
      {enableGlobalZipInstall && <ZipDropTarget />}
      <Suspense>
        <AutoBackup />
      </Suspense>
      <div className="layout__sidebar-menu" ref={sidebarRef}>
        <div className="layout__brand">{t("brand")}</div>
        {VIEW_GROUPS.map(({ label, views }, index) => (
          <Fragment key={label ?? index}>
            {label && <div className="layout__sidebar-group">{t(label)}</div>}
            {label === null && index > 0 && (
              <div className="layout__sidebar-spacer" />
            )}
            {views.map((v) => (
              <div
                className={`layout__sidebar-menu-item ${
                  view === v ? "layout__sidebar-menu-item--active" : ""
                }`}
                key={v}
                onClick={() => changeView(v)}
              >
                {t(v.toLowerCase().replace(/\s/g, "_"))}
                {v === "Downloads" && <DownloadsBadge />}
              </div>
            ))}
          </Fragment>
        ))}
        {isPending && <Loader />}
        <DownloadsStatus onOpen={() => changeView("Downloads")} />
        <CardFooter />
      </div>
      <div className="layout__content">
        <ErrorBoundary>
          <Suspense fallback={<Loader fullHeight />}>
            <div>
              {view === "Screenshots" && <Screenshots />}
              {view === "Cores" && <Cores />}
              {view === "Pocket Sync" && <About />}
              {view === "Settings" && <Settings />}
              {view === "Games" && <Games />}
              {view === "Update" && <Update />}
              {view === "Saves" && <Saves />}
              {view === "Save States" && <SaveStates />}
              {view === "Firmware" && <Firmware />}
              {view === "Platforms" && <Platforms />}
              {view === "Palettes" && <Palettes />}
              {view === "Fetch" && <Fetch />}
              {view === "Core Sources" && <CoreSources />}
              {view === "Clean Up" && <CleanUp />}
              {view === "Downloads" && <Downloads />}
            </div>
          </Suspense>
        </ErrorBoundary>
      </div>
    </div>
  )
}

const CardFooter = () => {
  const pocketPath = useAtomValue(pocketPathAtom)
  const { t } = useTranslation("layout")
  if (!pocketPath) return null
  return (
    <div className="layout__sidebar-card">
      <div className="layout__sidebar-card-label">{t("card")}</div>
      <div className="layout__sidebar-card-path" title={pocketPath}>
        {pocketPath}
      </div>
      <button
        className="layout__sidebar-card-switch"
        onClick={() => emit("pocket-connection", { connected: false })}
      >
        {t("switch_card")}
      </button>
    </div>
  )
}

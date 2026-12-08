import { ReactNode, startTransition, Suspense } from "react"
import { useAtomValue, useSetAtom } from "jotai"
import { useTranslation } from "react-i18next"
import { AppVersionSelector, coresListSelector } from "../../jotai/selectors"
import { installedCoresWithUpdatesSelector } from "../../jotai/cores/selectors"
import { updateAvailableSelector } from "../../jotai/firmware/selectors"
import { currentViewAtom, VIEWS_LIST } from "../../jotai/view/atoms"
import { AllPlatformImagesSelector } from "../../jotai/platforms/selectors"
import { pocketPathAtom } from "../../jotai/atoms"
import { NewsFeed } from "../newsFeed"
import { Link } from "../link"
import "./index.css"

type View = (typeof VIEWS_LIST)[number]

const useGoTo = () => {
  const setView = useSetAtom(currentViewAtom)
  return (view: View) =>
    startTransition(() => setView({ view, selected: null } as never))
}

export const About = () => {
  const { t } = useTranslation("home")
  const version = useAtomValue(AppVersionSelector)
  const pocketPath = useAtomValue(pocketPathAtom)

  return (
    <div className="home">
      <Suspense>
        <PlatformImagePreload />
      </Suspense>
      <header className="home__header">
        <div>
          <h1 className="home__title">{t("title")}</h1>
          <div className="home__subtitle">{pocketPath}</div>
        </div>
        <div className="home__version">{`v${version}`}</div>
      </header>

      <div className="home__cards">
        <Suspense fallback={<StatCard label={t("installed")} value="…" />}>
          <InstalledCard />
        </Suspense>
        <Suspense fallback={<StatCard label={t("updates")} value="…" />}>
          <UpdatesCard />
        </Suspense>
        <Suspense fallback={<StatCard label={t("firmware")} value="…" />}>
          <FirmwareCard />
        </Suspense>
      </div>

      <section className="home__section">
        <h3>{t("quick_actions")}</h3>
        <QuickActions />
      </section>

      <section className="home__section home__news">
        <Suspense
          fallback={<div className="news-feed" style={{ flexGrow: 1 }}></div>}
        >
          <NewsFeed deepLinks />
        </Suspense>
      </section>

      <footer className="home__credit">
        {t("based_on")}{" "}
        <Link href="https://github.com/neil-morrison44/pocket-sync">
          {"Pocket Sync"}
        </Link>
        {" · Neil Morrison"}
      </footer>
    </div>
  )
}

const StatCard = ({
  label,
  value,
  detail,
  tone,
  onClick,
}: {
  label: string
  value: ReactNode
  detail?: ReactNode
  tone?: "accent" | "good"
  onClick?: () => void
}) => (
  <div
    className={`home__card ${tone ? `home__card--${tone}` : ""} ${
      onClick ? "home__card--clickable" : ""
    }`}
    onClick={onClick}
  >
    <div className="home__card-label">{label}</div>
    <div className="home__card-value">{value}</div>
    {detail && <div className="home__card-detail">{detail}</div>}
  </div>
)

const InstalledCard = () => {
  const { t } = useTranslation("home")
  const cores = useAtomValue(coresListSelector)
  const goTo = useGoTo()
  return (
    <StatCard
      label={t("installed")}
      value={cores.length}
      detail={t("view_cores")}
      onClick={() => goTo("Cores")}
    />
  )
}

const UpdatesCard = () => {
  const { t } = useTranslation("home")
  const updates = useAtomValue(installedCoresWithUpdatesSelector)
  const goTo = useGoTo()
  return (
    <StatCard
      label={t("updates")}
      value={updates.length}
      tone={updates.length > 0 ? "accent" : "good"}
      detail={updates.length > 0 ? t("review_updates") : t("up_to_date")}
      onClick={() => goTo("Update")}
    />
  )
}

const FirmwareCard = () => {
  const { t } = useTranslation("home")
  const newFirmware = useAtomValue(updateAvailableSelector)
  const goTo = useGoTo()
  return (
    <StatCard
      label={t("firmware")}
      value={newFirmware ? `v${newFirmware}` : t("current")}
      tone={newFirmware ? "accent" : "good"}
      detail={newFirmware ? t("new_firmware") : t("firmware_ok")}
      onClick={() => goTo("Firmware")}
    />
  )
}

const QuickActions = () => {
  const { t } = useTranslation("home")
  const goTo = useGoTo()
  const actions: { view: View; title: string; text: string }[] = [
    { view: "Update", title: t("action_update"), text: t("action_update_text") },
    {
      view: "Core Sources",
      title: t("action_sources"),
      text: t("action_sources_text"),
    },
    { view: "Clean Up", title: t("action_clean"), text: t("action_clean_text") },
    { view: "Saves", title: t("action_saves"), text: t("action_saves_text") },
  ]
  return (
    <div className="home__actions">
      {actions.map((a) => (
        <button
          key={a.view}
          className="home__action"
          onClick={() => goTo(a.view)}
        >
          <span className="home__action-title">{a.title}</span>
          <span className="home__action-text">{a.text}</span>
        </button>
      ))}
    </div>
  )
}

const PlatformImagePreload = () => {
  useAtomValue(AllPlatformImagesSelector)
  return null
}

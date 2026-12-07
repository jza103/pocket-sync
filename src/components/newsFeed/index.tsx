import { useMemo, useState } from "react"
import { newsFeedAtom } from "../../jotai/newsFeed/atoms"
import { currentViewAtom } from "../../jotai/view/atoms"
import { Link } from "../link"
import { useTranslation, Trans } from "react-i18next"

import "./index.css"
import { TimeAgo } from "./timeAgo"
import { useSetAtom } from "jotai"
import { useSmoothedAtomValue } from "../../utils/jotai"

type NewsFeedProps = {
  deepLinks?: boolean
}

const PAGE = 12

export const NewsFeed = ({ deepLinks = false }: NewsFeedProps) => {
  const { items, lastUpdated } = useSmoothedAtomValue(newsFeedAtom)
  const viewCore = useSetAtom(currentViewAtom)
  const { t } = useTranslation("news_feed")
  const [shown, setShown] = useState(PAGE)
  const dateFormat = useMemo(
    () => new Intl.DateTimeFormat(undefined, { month: "short", day: "numeric" }),
    []
  )

  return (
    <div className="news-feed">
      <div className="news-feed__title">
        <span className="news-feed__heading">
          <Trans t={t} i18nKey={"updates_from"}>
            {"_"}
            <Link href="https://openfpga-library.github.io/analogue-pocket/">
              {"_"}
            </Link>
          </Trans>
        </span>
        <span className="news-feed__title-last-updated">
          <Trans t={t} i18nKey={"last_updated"}>
            {"_"}
            <TimeAgo since={lastUpdated} />
          </Trans>
        </span>
      </div>
      <div className="news-feed__list">
        {items.slice(0, shown).map((i) => (
          <div
            key={`${i.title}-${i.published.toTimeString()}`}
            className={`news-feed__item news-feed__item--${
              i.type
            } news-feed__item--${deepLinks ? "link" : "not-link"}`}
            title={`${i.title} · ${i.published.toLocaleString()}`}
            onClick={() => {
              if (!deepLinks) return
              viewCore({ view: "Cores", selected: i.coreName })
            }}
          >
            <span className={`news-feed__kind news-feed__kind--${i.type}`}>
              {t(`kind.${i.type}`, { defaultValue: i.type })}
            </span>
            <span className="news-feed__item-title">{i.title}</span>
            <span className="news-feed__item-published">
              {dateFormat.format(i.published)}
            </span>
          </div>
        ))}
      </div>
      {items.length > shown && (
        <button
          className="news-feed__more"
          onClick={() => setShown((s) => s + PAGE * 2)}
        >
          {t("show_more", { count: items.length - shown })}
        </button>
      )}
    </div>
  )
}

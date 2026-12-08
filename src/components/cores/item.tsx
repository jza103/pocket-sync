import {
  CoreAuthorImageSelectorFamily,
  CoreInfoSelectorFamily,
  CoreMainPlatformIdSelectorFamily,
} from "../../jotai/selectors"

import { PlatformInfoSelectorFamily } from "../../jotai/platforms/selectors"

import "./index.css"
import { Version } from "./version"
import { SearchContextSelfHidingConsumer } from "../search/context"
import { InventoryItem } from "../../types"
import { useUpdateAvailable } from "../../hooks/useUpdateAvailable"
import { KeyIcon } from "./icons/keyIcon"
import { useTranslation } from "react-i18next"
import { useInventoryItem } from "../../hooks/useInventoryItem"
import {
  CorePlatformSelectorFamily,
  PlatformInventoryImageSelectorFamily,
} from "../../jotai/inventory/selectors"
import { PlatformImage } from "./platformImage"
import { AnalogizerIcon } from "./icons/AnalogizerIcon"
import { PocketSyncConfigSelector } from "../../jotai/config/selectors"
import { useAtomValue } from "jotai"
import { aiCheckAtom } from "../../jotai/cores/atoms"
import { useMemo } from "react"
import { coreRanksAtom } from "../../jotai/cores/popularity"

type CoreItemProps = {
  coreName: string
  onClick: () => void
}

export const CoreItem = ({ coreName, onClick }: CoreItemProps) => {
  const { core } = useAtomValue(CoreInfoSelectorFamily(coreName))
  const imageSrc = useAtomValue(CoreAuthorImageSelectorFamily(coreName))
  const mainPlatformId = useAtomValue(
    CoreMainPlatformIdSelectorFamily(coreName)
  )
  const { platform } = useAtomValue(PlatformInfoSelectorFamily(mainPlatformId))
  const canUpdate = useUpdateAvailable(coreName)
  const inventoryItem = useInventoryItem(coreName)
  const config = useAtomValue(PocketSyncConfigSelector)

  const aiCheck = useAtomValue(aiCheckAtom)
  const coreAIScore = useMemo(
    () => aiCheck[coreName]?.overall_score ?? 0,
    [coreName, aiCheck]
  )

  const showAIScore = config.hide_ai_score !== true

  return (
    <SearchContextSelfHidingConsumer
      fields={[
        core.metadata.shortname,
        core.metadata.author,
        platform.manufacturer,
        platform.name,
        platform.category || "",
        `${platform.year}`,
      ]}
      otherFn={({ onlyUpdates, category, onlySaveStates }) => {
        if (category !== "All") {
          if (platform.category !== category) return false
        }
        if (onlySaveStates && !core.framework.sleep_supported) return false

        if (!onlyUpdates) return true
        return canUpdate !== null
      }}
    >
      <div className="cores__item" role="button" onClick={onClick}>
        <PlatformImage
          className="cores__platform-image"
          platformId={mainPlatformId}
        />

        <div className="cores__info-blurb">
          <div className="cores__info-blurb-name">
            {core.metadata.shortname}
          </div>

          <Version coreName={coreName} />

          <div className="cores__author-tag">
            <img className="cores__author-tag-image" src={imageSrc} />
            {core.metadata.author}
          </div>
          <div className="cores__badges">
            {core.framework.sleep_supported && <SaveStatesBadge />}
            <RankBadge coreId={coreName} />
          </div>
        </div>
        {inventoryItem && inventoryItem.releases[0].updaters?.license && (
          <SponsorBanner />
        )}
        {coreName.endsWith("_Analogizer") && (
          <div className="cores__item-analogizer">
            <AnalogizerIcon />
          </div>
        )}
        {showAIScore && coreAIScore > 0 && (
          <div
            className="cores__item-ai-score"
            style={{ opacity: coreAIScore }}
          >
            {"AI"}
          </div>
        )}
      </div>
    </SearchContextSelfHidingConsumer>
  )
}

type NotInstalledCoreItemProps = {
  inventoryItem: InventoryItem
  onClick: () => void
}

export const NotInstalledCoreItem = ({
  inventoryItem,
  onClick,
}: NotInstalledCoreItemProps) => {
  const { id: identifier } = inventoryItem
  const version = inventoryItem.releases[0].core.metadata.version
  const platform_id = inventoryItem.releases[0].core.metadata.platform_ids[0]
  const requires_license = inventoryItem.releases[0].updaters?.license
  const sleepSupported =
    inventoryItem.releases[0].core.framework?.sleep_supported === true

  const imageUrl = useAtomValue(
    PlatformInventoryImageSelectorFamily(platform_id)
  )

  const platform = useAtomValue(CorePlatformSelectorFamily(platform_id))

  const config = useAtomValue(PocketSyncConfigSelector)
  const authorImageUrl = `https://openfpga-library.github.io/analogue-pocket/assets/images/authors/${identifier}.png`
  const [author] = identifier.split(".")

  const aiCheck = useAtomValue(aiCheckAtom)
  const coreAIScore = useMemo(
    () => aiCheck[identifier]?.overall_score ?? 0,
    [identifier, aiCheck]
  )

  const showAIScore = config.hide_ai_score !== true

  if (config.hidden_cores && config.hidden_cores.includes(identifier))
    return null

  return (
    <SearchContextSelfHidingConsumer
      fields={[platform_id, identifier, inventoryItem.repository?.owner || ""]}
      otherFn={({ category, onlySaveStates }) => {
        if (onlySaveStates && !sleepSupported) return false
        if (category === "All") return true
        return category === platform?.category
      }}
    >
      <div className="cores__item cores__item--not-installed" onClick={onClick}>
        <img
          className="cores__platform-image"
          src={imageUrl}
          height="165"
          width="521"
        ></img>
        {identifier.endsWith("_Analogizer") && (
          <div className="cores__item-analogizer">
            <AnalogizerIcon />
          </div>
        )}
        {showAIScore && coreAIScore > 0 && (
          <div
            className="cores__item-ai-score"
            style={{ opacity: coreAIScore }}
          >
            {"AI"}
          </div>
        )}
        <div className="cores__info-blurb">
          <div className="cores__info-blurb-name">{platform_id}</div>
          <div className="version">{version}</div>
          <div className="cores__author-tag">
            <img className="cores__author-tag-image" src={authorImageUrl} />

            {author}
          </div>
          <div className="cores__badges">
            {sleepSupported && <SaveStatesBadge />}
            <RankBadge coreId={identifier} />
          </div>
          {requires_license && <SponsorBanner />}
        </div>
      </div>
    </SearchContextSelfHidingConsumer>
  )
}

const SponsorBanner = () => {
  const { t } = useTranslation("core_info")
  return (
    <div
      className="cores__item-sponsor-banner"
      title={t("requires_license.all")}
    >
      <KeyIcon />
    </div>
  )
}

export const SaveStatesBadge = ({ inline }: { inline?: boolean }) => {
  const { t } = useTranslation("cores")
  return (
    <div
      className={`cores__save-states ${inline ? "cores__save-states--inline" : ""}`}
      title={t("save_states_tip")}
    >
      {t("save_states_badge")}
    </div>
  )
}

const compact = new Intl.NumberFormat(undefined, { notation: "compact" })

export const RankBadge = ({ coreId, inline }: { coreId: string; inline?: boolean }) => {
  const { t } = useTranslation("cores")
  const ranks = useAtomValue(coreRanksAtom)
  const r = ranks.get(coreId)
  if (!r) return null
  return (
    <div
      className={`cores__rank cores__rank--${r.rank === 1 ? "top" : "other"} ${
        inline ? "cores__save-states--inline" : ""
      }`}
      title={t("rank_tip", { downloads: r.downloads, of: r.of })}
    >
      {r.rank === 1 ? `★ ${t("most_popular")}` : t("rank", { rank: r.rank, of: r.of })}
      {` · ${compact.format(r.downloads)}`}
    </div>
  )
}

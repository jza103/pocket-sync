import { useMemo } from "react"
import { useTranslation } from "react-i18next"
import { InventoryItem } from "../../types"
import { Details } from "../shared/details"
import { Discover } from "."

/** "Other versions of this core": forks and similar repos on GitHub. */
export const CoreAlternatives = ({
  coreName,
  inventoryItem,
  platformIds,
}: {
  coreName: string
  inventoryItem?: InventoryItem | null
  platformIds: string[]
}) => {
  const { t } = useTranslation("discover")
  const repo =
    inventoryItem?.repository.platform === "github"
      ? `${inventoryItem.repository.owner}/${inventoryItem.repository.name}`
      : null
  const terms = useMemo(
    () => (platformIds.length > 0 ? platformIds : [coreName.split(".").pop() ?? coreName]),
    [platformIds, coreName]
  )
  return (
    <div className="core-info__info-row">
      <Details title={t("alternatives")}>
        <Discover repo={repo} terms={terms} />
      </Details>
    </div>
  )
}

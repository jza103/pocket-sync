import { useAtomValue } from "jotai"
import { useTranslation } from "react-i18next"
import { DataJSONSelectorFamily } from "../../../jotai/selectors"

type Slot = { name?: string; extensions?: string[] }

/** The data slots that take files (games, discs, BIOS picks...). */
export const fileSlots = (slots: Slot[]) =>
  slots
    .filter((s) => (s.extensions ?? []).length > 0)
    .map((s) => ({
      name: s.name ?? "",
      extensions: Array.from(
        new Set((s.extensions ?? []).map((e) => e.toLowerCase()))
      ),
    }))

export const ExtensionChips = ({ extensions }: { extensions: string[] }) => (
  <span className="file-types">
    {extensions.map((e) => (
      <span className="file-types__chip" key={e}>
        {`.${e}`}
      </span>
    ))}
  </span>
)

export const GameFileTypes = ({ slots }: { slots: Slot[] }) => {
  const { t } = useTranslation("core_info")
  const withFiles = fileSlots(slots)
  if (withFiles.length === 0) return null
  return (
    <div className="core-info__info-row core-info__file-types">
      <strong>
        {t("file_types")}
        {":"}
      </strong>
      <div className="file-types__slots">
        {withFiles.map((s, i) => (
          <div key={i} className="file-types__slot">
            {withFiles.length > 1 && (
              <span className="file-types__slot-name">{s.name}</span>
            )}
            <ExtensionChips extensions={s.extensions} />
          </div>
        ))}
      </div>
    </div>
  )
}

export const InstalledGameFileTypes = ({ coreName }: { coreName: string }) => {
  const data = useAtomValue(DataJSONSelectorFamily(coreName))
  return <GameFileTypes slots={data.data.data_slots} />
}

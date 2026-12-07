import { useAtomValue } from "jotai"
import { useTranslation } from "react-i18next"
import prettyBytes from "pretty-bytes"
import {
  activeTransfersAtom,
  transfersAtom,
} from "../../jotai/transfers/atoms"
import "./index.css"

/** Count shown next to "Downloads" in the sidebar. */
export const DownloadsBadge = () => {
  const active = useAtomValue(activeTransfersAtom)
  const { queue } = useAtomValue(transfersAtom)
  if (active.length > 0)
    return <span className="downloads-badge">{active.length}</span>
  if (queue.fileCount > 0)
    return (
      <span className="downloads-badge downloads-badge--queued">
        {queue.items.length || 1}
      </span>
    )
  return null
}

/** Small live status above the card footer while something is happening. */
export const DownloadsStatus = ({ onOpen }: { onOpen: () => void }) => {
  const { t } = useTranslation("downloads")
  const active = useAtomValue(activeTransfersAtom)
  const { queue } = useAtomValue(transfersAtom)
  const running = active.find((a) => a.status === "running")

  if (!running && active.length === 0 && queue.fileCount === 0) return null

  return (
    <button className="downloads-status" onClick={onOpen}>
      {running ? (
        <>
          <div className="downloads-status__title">
            {running.kind === "push" ? t("pushing") : running.label}
          </div>
          <ProgressBar value={running.progress} />
          <div className="downloads-status__detail">
            {active.length > 1
              ? t("more_waiting", { count: active.length - 1 })
              : running.detail ?? ""}
          </div>
        </>
      ) : (
        <>
          <div className="downloads-status__title">{t("queue_ready")}</div>
          <div className="downloads-status__detail">
            {t("queue_ready_detail", {
              count: queue.items.length || queue.fileCount,
              size: prettyBytes(queue.bytes),
            })}
          </div>
        </>
      )}
    </button>
  )
}

export const ProgressBar = ({ value }: { value: number | null }) => (
  <div
    className={`downloads-bar ${value === null ? "downloads-bar--busy" : ""}`}
  >
    <div
      className="downloads-bar__fill"
      style={{ width: value === null ? undefined : `${Math.round(value * 100)}%` }}
    />
  </div>
)

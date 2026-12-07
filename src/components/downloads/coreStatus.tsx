import { useMemo } from "react"
import { useAtomValue, useSetAtom } from "jotai"
import { useTranslation } from "react-i18next"
import { TransferForCoreAtom } from "../../jotai/transfers/atoms"
import { currentViewAtom } from "../../jotai/view/atoms"
import { ProgressBar } from "./status"

/** Shows the latest background download for a core, e.g. on its page. */
export const CoreDownloadStatus = ({ coreName }: { coreName: string }) => {
  const { t } = useTranslation("downloads")
  const taskAtom = useMemo(() => TransferForCoreAtom(coreName), [coreName])
  const task = useAtomValue(taskAtom)
  const setView = useSetAtom(currentViewAtom)
  if (!task) return null
  if (task.status === "done" && Date.now() / 1000 - task.addedAt > 600)
    return null

  return (
    <div
      className={`core-download-status core-download-status--${task.status}`}
      onClick={() => setView({ view: "Downloads", selected: null })}
      title={t("open_downloads")}
    >
      <div className="core-download-status__row">
        <span>{task.label}</span>
        <span>
          {t(`status.${task.status}`)}
          {task.destination === "queue" ? ` · ${t("to_queue")}` : ""}
        </span>
      </div>
      {(task.status === "running" || task.status === "waiting") && (
        <ProgressBar value={task.status === "waiting" ? 0 : task.progress} />
      )}
      {task.error && <div className="core-download-status__error">{task.error}</div>}
    </div>
  )
}

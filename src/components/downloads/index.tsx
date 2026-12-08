import { useState } from "react"
import { useAtomValue } from "jotai"
import { useTranslation } from "react-i18next"
import prettyBytes from "pretty-bytes"
import { transfersAtom } from "../../jotai/transfers/atoms"
import {
  invokeTransfersCancel,
  invokeTransfersClearFinished,
  invokeTransfersDiscardQueue,
  invokeTransfersPush,
  invokeTransfersSetSettings,
  TransferDestination,
  TransferTask,
} from "../../utils/invokes"
import { open as openDialog, confirm } from "../../host/dialog"
import { openFolder } from "../../utils/openFolder"
import { ProgressBar } from "./status"
import "./index.css"

export const Downloads = () => {
  const { t } = useTranslation("downloads")
  const { tasks, queue, settings } = useAtomValue(transfersAtom)
  const [error, setError] = useState<string | null>(null)

  const run = async (f: () => Promise<unknown>) => {
    setError(null)
    try {
      await f()
    } catch (e) {
      setError(String((e as Error)?.message ?? e))
    }
  }

  const setDestination = (d: TransferDestination) =>
    run(() => invokeTransfersSetSettings(d, settings.queueDir))

  const pickFolder = () =>
    run(async () => {
      const dir = await openDialog({
        directory: true,
        title: t("pick_queue_folder"),
        defaultPath: queue.dir || settings.defaultQueueDir,
      })
      if (dir) await invokeTransfersSetSettings(settings.destination, dir)
    })

  const active = tasks.filter(
    (x) => x.status === "running" || x.status === "waiting"
  )
  const finished = tasks
    .filter((x) => x.status !== "running" && x.status !== "waiting")
    .reverse()
  const pushing = active.some((x) => x.kind === "push")

  return (
    <div className="downloads">
      <h1>{t("title")}</h1>
      <p className="downloads__intro">{t("intro")}</p>

      <section className="downloads__panel">
        <h3>{t("where_title")}</h3>
        <div className="downloads__choice">
          <ChoiceButton
            selected={settings.destination === "card"}
            onClick={() => setDestination("card")}
            title={t("dest_card")}
            text={t("dest_card_text")}
          />
          <ChoiceButton
            selected={settings.destination === "queue"}
            onClick={() => setDestination("queue")}
            title={t("dest_queue")}
            text={t("dest_queue_text")}
          />
        </div>
        {settings.destination === "queue" && (
          <div className="downloads__folder">
            <span>{t("queue_folder")}</span>
            <code title={queue.dir}>{queue.dir}</code>
            <button onClick={pickFolder}>{t("change")}</button>
            {settings.queueDir && (
              <button
                onClick={() =>
                  run(() =>
                    invokeTransfersSetSettings(settings.destination, null)
                  )
                }
              >
                {t("use_default")}
              </button>
            )}
          </div>
        )}
      </section>

      {error && <div className="downloads__error">{error}</div>}

      {(queue.fileCount > 0 || pushing) && (
        <section className="downloads__panel downloads__panel--queue">
          <div className="downloads__panel-head">
            <h3>
              {t("queue_title", {
                count: queue.items.length || queue.fileCount,
                size: prettyBytes(queue.bytes),
              })}
            </h3>
            <div className="downloads__buttons">
              <button onClick={() => openFolder(queue.dir)}>
                {t("open_folder")}
              </button>
              <button
                disabled={pushing}
                onClick={() =>
                  run(async () => {
                    const ok = await confirm(t("discard_confirm"), {
                      title: t("discard"),
                      kind: "warning",
                    })
                    if (ok) await invokeTransfersDiscardQueue()
                  })
                }
              >
                {t("discard")}
              </button>
              <button
                className="button--primary"
                disabled={pushing}
                onClick={() => run(invokeTransfersPush)}
              >
                {pushing ? t("pushing") : t("push")}
              </button>
            </div>
          </div>
          <p className="downloads__muted">
            {t("queue_text", { files: queue.fileCount })}
          </p>
          <ul className="downloads__queue-list">
            {queue.items.map((i, n) => (
              <li key={n}>
                <span>{i.label}</span>
                {i.bytes > 0 && (
                  <span className="downloads__muted">
                    {prettyBytes(i.bytes)}
                  </span>
                )}
              </li>
            ))}
          </ul>
        </section>
      )}

      <section className="downloads__panel">
        <div className="downloads__panel-head">
          <h3>{t("activity")}</h3>
          {finished.length > 0 && (
            <button onClick={() => run(invokeTransfersClearFinished)}>
              {t("clear_finished")}
            </button>
          )}
        </div>
        {tasks.length === 0 && (
          <p className="downloads__muted">{t("nothing_yet")}</p>
        )}
        <div className="downloads__list">
          {[...active, ...finished].map((task) => (
            <TaskRow key={task.id} task={task} />
          ))}
        </div>
      </section>
    </div>
  )
}

const ChoiceButton = ({
  selected,
  onClick,
  title,
  text,
}: {
  selected: boolean
  onClick: () => void
  title: string
  text: string
}) => (
  <button
    className={`downloads__choice-item ${
      selected ? "downloads__choice-item--selected" : ""
    }`}
    onClick={onClick}
  >
    <span className="downloads__choice-title">{title}</span>
    <span className="downloads__choice-text">{text}</span>
  </button>
)

const TaskRow = ({ task }: { task: TransferTask }) => {
  const { t } = useTranslation("downloads")
  const live = task.status === "running" || task.status === "waiting"
  return (
    <div className={`downloads__task downloads__task--${task.status}`}>
      <div className="downloads__task-main">
        <div className="downloads__task-title">
          {task.kind === "push" ? t("push_task") : task.label}
        </div>
        <div className="downloads__task-meta">
          {task.coreId && task.kind !== "core" && <span>{task.coreId}</span>}
          <span className="downloads__tag">
            {task.kind === "push"
              ? t("to_card")
              : task.destination === "queue"
              ? t("to_queue")
              : t("to_card")}
          </span>
          <span className={`downloads__state downloads__state--${task.status}`}>
            {t(`status.${task.status}`)}
          </span>
          {task.bytesDone > 0 && <span>{prettyBytes(task.bytesDone)}</span>}
          {task.status === "running" && task.detail && (
            <span className="downloads__muted">{task.detail}</span>
          )}
        </div>
        {task.status === "running" && <ProgressBar value={task.progress} />}
        {task.error && <div className="downloads__task-error">{task.error}</div>}
      </div>
      {live && (
        <button onClick={() => invokeTransfersCancel(task.id)}>
          {t("cancel")}
        </button>
      )}
    </div>
  )
}

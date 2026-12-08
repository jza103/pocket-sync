import { useEffect, useMemo, useState } from "react"
import { useTranslation } from "react-i18next"
import prettyBytes from "pretty-bytes"
import { Modal } from "../modal"
import {
  invokeUninstallCore,
  invokeUninstallPreview,
  UninstallItem,
} from "../../utils/invokes"
import "./index.css"

type Props = {
  coreName: string
  onClose: () => void
  onDone: () => void
}

/** Asks how much to remove, shows exactly which folders go, then removes them. */
export const UninstallModal = ({ coreName, onClose, onDone }: Props) => {
  const { t } = useTranslation("uninstall_core")
  const [everything, setEverything] = useState(false)
  const [items, setItems] = useState<UninstallItem[] | null>(null)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    let live = true
    setItems(null)
    invokeUninstallPreview(coreName, everything)
      .then((i) => live && setItems(i))
      .catch((e) => live && setError(String(e?.message ?? e)))
    return () => {
      live = false
    }
  }, [coreName, everything])

  const total = useMemo(
    () => (items ?? []).reduce((a, i) => a + i.size, 0),
    [items]
  )
  const userData = (items ?? []).some(
    (i) => i.kind === "games" || i.kind === "saves"
  )

  const remove = async () => {
    setBusy(true)
    setError(null)
    try {
      await invokeUninstallCore(coreName, everything)
      onDone()
    } catch (e) {
      setError(String((e as Error)?.message ?? e))
      setBusy(false)
    }
  }

  return (
    <Modal className="uninstall">
      <h2>{t("title", { core: coreName })}</h2>

      <div className="uninstall__choices">
        <label
          className={`uninstall__choice ${!everything ? "uninstall__choice--on" : ""}`}
        >
          <input
            type="radio"
            checked={!everything}
            onChange={() => setEverything(false)}
          />
          <span>
            <b>{t("core_only")}</b>
            <span>{t("core_only_text")}</span>
          </span>
        </label>
        <label
          className={`uninstall__choice ${everything ? "uninstall__choice--on" : ""}`}
        >
          <input
            type="radio"
            checked={everything}
            onChange={() => setEverything(true)}
          />
          <span>
            <b>{t("everything")}</b>
            <span>{t("everything_text")}</span>
          </span>
        </label>
      </div>

      <div className="uninstall__list">
        {items === null && !error && <div>{t("checking")}</div>}
        {items?.length === 0 && <div>{t("nothing")}</div>}
        {items?.map((i) => (
          <div key={i.path} className={`uninstall__item uninstall__item--${i.kind}`}>
            <code>{i.path}</code>
            <span className="uninstall__kind">{t(`kind.${i.kind}`)}</span>
            <span className="uninstall__size">
              {t("files", { count: i.fileCount })} · {prettyBytes(i.size)}
            </span>
          </div>
        ))}
      </div>

      {everything && userData && (
        <div className="uninstall__warning">{t("user_data_warning")}</div>
      )}
      {error && <div className="uninstall__error">{error}</div>}

      <div className="uninstall__buttons">
        <button onClick={onClose} disabled={busy}>
          {t("cancel")}
        </button>
        <button
          className="button--primary uninstall__go"
          disabled={busy || !items || items.length === 0}
          onClick={remove}
        >
          {busy
            ? t("removing")
            : t("remove", { size: prettyBytes(total) })}
        </button>
      </div>
    </Modal>
  )
}

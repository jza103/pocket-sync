import { useCallback, useMemo, useState } from "react"
import { useTranslation } from "react-i18next"
import prettyBytes from "pretty-bytes"
import {
  OrphanItem,
  OrphanRisk,
  OrphanScan,
  invokeRemoveOrphans,
  invokeScanForOrphans,
} from "../../utils/invokes"
import { confirm } from "../../host/dialog"
import { openFolder } from "../../utils/openFolder"
import "./index.css"

const GROUP_ORDER: OrphanRisk[] = ["config", "coreFiles", "empty", "userData"]

type Result = { removed: number; backupFolder: string | null; failed: [string, string][] }

export const CleanUp = () => {
  const { t } = useTranslation("clean_up")
  const [scan, setScan] = useState<OrphanScan | null>(null)
  const [scanning, setScanning] = useState(false)
  const [selected, setSelected] = useState<Set<string>>(new Set())
  const [backup, setBackup] = useState(true)
  const [removing, setRemoving] = useState(false)
  const [result, setResult] = useState<Result | null>(null)
  const [error, setError] = useState<string | null>(null)

  const runScan = useCallback(async () => {
    setScanning(true)
    setError(null)
    try {
      const s = await invokeScanForOrphans()
      setScan(s)
      setSelected(
        new Set(s.items.filter((i) => i.selectedByDefault).map((i) => i.path))
      )
    } catch (err) {
      setError(String(err))
    } finally {
      setScanning(false)
    }
  }, [])

  const groups = useMemo(() => {
    const map = new Map<OrphanRisk, OrphanItem[]>()
    for (const item of scan?.items ?? []) {
      map.set(item.risk, [...(map.get(item.risk) ?? []), item])
    }
    return GROUP_ORDER.filter((g) => map.has(g)).map(
      (g) => [g, map.get(g) ?? []] as const
    )
  }, [scan])

  const toggle = (path: string, on: boolean) =>
    setSelected((s) => {
      const next = new Set(s)
      if (on) next.add(path)
      else next.delete(path)
      return next
    })

  const onRemove = useCallback(async () => {
    if (!scan) return
    const paths = [...selected]
    if (paths.length === 0) return
    const hasUserData = scan.items.some(
      (i) => i.risk === "userData" && selected.has(i.path)
    )
    if (hasUserData && !(await confirm(t("confirm_userdata")))) return
    if (!backup && !(await confirm(t("confirm_delete", { count: paths.length }))))
      return

    setRemoving(true)
    try {
      const r = await invokeRemoveOrphans(paths, backup)
      setResult({
        removed: r.removed.length,
        backupFolder: r.backupFolder,
        failed: r.failed,
      })
      await runScan()
    } catch (err) {
      setError(String(err))
    } finally {
      setRemoving(false)
    }
  }, [scan, selected, backup, runScan, t])

  return (
    <div className="clean-up">
      <h2>{t("title")}</h2>
      <p className="clean-up__intro">{t("intro")}</p>

      <div className="clean-up__controls">
        <button
          className="button--primary"
          onClick={runScan}
          disabled={scanning || removing}
        >
          {scanning ? t("scanning") : scan ? t("rescan") : t("scan")}
        </button>
      </div>

      {error && <div className="clean-up__error">{error}</div>}

      {result && (
        <div className="clean-up__result">
          <div>{t("done", { count: result.removed })}</div>
          {result.backupFolder && result.removed > 0 && (
            <div
              className="clean-up__link"
              onClick={() =>
                result.backupFolder && openFolder(result.backupFolder)
              }
            >
              {t("done_backup", { folder: result.backupFolder })}
            </div>
          )}
          {result.failed.map(([path, message]) => (
            <div key={path} className="clean-up__error">
              {t("failed", { path, message })}
            </div>
          ))}
        </div>
      )}

      {scan && (
        <>
          <p>
            {t("summary", {
              installed: scan.installedCores.length,
              platforms: scan.platformsInUse.length,
            })}
          </p>
          {scan.unreadableCores.length > 0 && (
            <div className="clean-up__error">
              {t("unreadable", { cores: scan.unreadableCores.join(", ") })}
            </div>
          )}
          {scan.items.length === 0 ? (
            <p className="clean-up__tidy">{t("nothing")}</p>
          ) : (
            <>
              {groups.map(([risk, items]) => (
                <section key={risk} className="clean-up__group">
                  <h3>{t(`group_${risk}`)}</h3>
                  <ul>
                    {items.map((item) => (
                      <li key={item.path}>
                        <label className="clean-up__item">
                          <input
                            type="checkbox"
                            checked={selected.has(item.path)}
                            onChange={({ target }) =>
                              toggle(item.path, target.checked)
                            }
                          />
                          <div>
                            <div className="clean-up__path">
                              {item.path}
                              {item.isDir ? "/" : ""}
                            </div>
                            <div className="clean-up__reason">
                              {item.reason}
                              {" · "}
                              {t("files", {
                                count: item.fileCount,
                                size: prettyBytes(item.size),
                              })}
                            </div>
                          </div>
                        </label>
                      </li>
                    ))}
                  </ul>
                </section>
              ))}

              <div className="clean-up__footer">
                <button
                  onClick={() =>
                    setSelected(new Set(scan.items.map((i) => i.path)))
                  }
                >
                  {t("select_all")}
                </button>
                <button onClick={() => setSelected(new Set())}>
                  {t("select_none")}
                </button>
                <label className="clean-up__backup">
                  <input
                    type="checkbox"
                    checked={backup}
                    onChange={({ target }) => setBackup(target.checked)}
                  />
                  {t("backup")}
                </label>
                <button
                  className="clean-up__remove button--primary"
                  onClick={onRemove}
                  disabled={removing || selected.size === 0}
                >
                  {removing
                    ? t("removing")
                    : t("remove", { count: selected.size })}
                </button>
              </div>
            </>
          )}
        </>
      )}
    </div>
  )
}

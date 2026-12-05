import {
  startTransition,
  Suspense,
  useCallback,
  useEffect,
  useState,
} from "react"
import { Discover } from "../discover"
import { useTranslation } from "react-i18next"
import { useAtomValue, useSetAtom } from "jotai"
import {
  coreInventoryAtom,
  customSourcesRevisionAtom,
} from "../../jotai/inventory/atoms"
import {
  CustomSource,
  invokeAddCustomSource,
  invokeListCustomSources,
  invokeRemoveCustomSource,
} from "../../utils/invokes"
import { useSmoothedAtomValue } from "../../utils/jotai"
import { Link } from "../link"
import "./index.css"

export const CoreSources = () => {
  const { t } = useTranslation("core_sources")
  const [sources, setSources] = useState<CustomSource[]>([])
  const [kind, setKind] = useState<CustomSource["kind"]>("github")
  const [value, setValue] = useState("")
  const [prerelease, setPrerelease] = useState(false)
  const [adding, setAdding] = useState(false)
  const [addError, setAddError] = useState<string | null>(null)
  const bumpRevision = useSetAtom(customSourcesRevisionAtom)

  useEffect(() => {
    invokeListCustomSources().then(setSources)
  }, [])

  const refresh = useCallback(
    () => startTransition(() => bumpRevision((r) => r + 1)),
    [bumpRevision]
  )

  const onAdd = useCallback(async () => {
    if (!value.trim()) return
    setAdding(true)
    setAddError(null)
    try {
      setSources(await invokeAddCustomSource(kind, value, prerelease))
      setValue("")
      refresh()
    } catch (err) {
      setAddError(String(err))
    } finally {
      setAdding(false)
    }
  }, [kind, value, prerelease, refresh])

  const onRemove = useCallback(
    async (sourceValue: string) => {
      setSources(await invokeRemoveCustomSource(sourceValue))
      refresh()
    },
    [refresh]
  )

  return (
    <div className="core-sources">
      <h2>{t("title")}</h2>
      <p className="core-sources__intro">{t("intro")}</p>

      <div className="core-sources__add">
        <select
          value={kind}
          onChange={({ target }) =>
            setKind(target.value as CustomSource["kind"])
          }
        >
          <option value="github">{t("kind_github")}</option>
          <option value="feed">{t("kind_feed")}</option>
        </select>
        <input
          type="text"
          value={value}
          placeholder={
            kind === "github" ? t("placeholder_github") : t("placeholder_feed")
          }
          onChange={({ target }) => setValue(target.value)}
          onKeyDown={(e) => e.key === "Enter" && onAdd()}
        />
        {kind === "github" && (
          <label className="core-sources__checkbox">
            <input
              type="checkbox"
              checked={prerelease}
              onChange={({ target }) => setPrerelease(target.checked)}
            />
            {t("prerelease")}
          </label>
        )}
        <button
          className="button--primary"
          onClick={onAdd}
          disabled={adding || !value.trim()}
        >
          {adding ? t("adding") : t("add")}
        </button>
      </div>
      {addError && (
        <div className="core-sources__error">
          {t("error", { message: addError })}
        </div>
      )}

      {sources.length === 0 ? (
        <p>{t("none")}</p>
      ) : (
        <>
          <ul className="core-sources__list">
            {sources.map((source) => (
              <SourceRow
                key={`${source.kind}:${source.value}`}
                source={source}
                onRemove={() => onRemove(source.value)}
              />
            ))}
          </ul>
          <button onClick={refresh}>{t("refresh")}</button>
          <p className="core-sources__tip">{t("github_token_tip")}</p>
        </>
      )}
      <LibraryStatus />
      <FindCores />
    </div>
  )
}

const FindCores = () => {
  const { t } = useTranslation("discover")
  const [text, setText] = useState("")
  const [terms, setTerms] = useState<string[] | null>(null)
  const run = () => {
    const words = text.split(/\s+/).filter(Boolean)
    if (words.length) setTerms(words)
  }
  return (
    <section className="core-sources__find">
      <h3>{t("title")}</h3>
      <p className="core-sources__intro">{t("intro")}</p>
      <div className="core-sources__add">
        <input
          type="text"
          value={text}
          placeholder={t("placeholder")}
          onChange={({ target }) => setText(target.value)}
          onKeyDown={(e) => e.key === "Enter" && run()}
        />
        <button className="button--primary" onClick={run} disabled={!text.trim()}>
          {t("search")}
        </button>
      </div>
      {terms && (
        <Suspense fallback={null}>
          <Discover key={terms.join(" ")} terms={terms} autoStart />
        </Suspense>
      )}
    </section>
  )
}

const SourceRow = ({
  source,
  onRemove,
}: {
  source: CustomSource
  onRemove: () => void
}) => {
  const { t } = useTranslation("core_sources")
  const inventory = useSmoothedAtomValue(coreInventoryAtom)
  const cores = inventory.cores.data.filter(
    (c) => c.source?.value.toLowerCase() === source.value.toLowerCase()
  )
  const error = inventory.customSourceErrors.find(
    (e) => e.source.toLowerCase() === source.value.toLowerCase()
  )

  return (
    <li className="core-sources__item">
      <div className="core-sources__item-main">
        <strong>
          {source.kind === "github" ? (
            <Link href={`https://github.com/${source.value}`}>
              {source.value}
            </Link>
          ) : (
            source.value
          )}
        </strong>
        {error ? (
          <div className="core-sources__error">
            {t("error", { message: error.message })}
          </div>
        ) : (
          <div>
            {t("cores_found", {
              count: cores.length,
              names: cores
                .map(
                  (c) => `${c.id} ${c.releases[0]?.core.metadata.version ?? ""}`
                )
                .join(", "),
            })}
          </div>
        )}
      </div>
      <button onClick={onRemove}>{t("remove")}</button>
    </li>
  )
}

const LibraryStatus = () => {
  const { t } = useTranslation("core_sources")
  const inventory = useAtomValue(coreInventoryAtom)
  if (!inventory.libraryError) return null
  return (
    <div className="core-sources__error">
      {t("library_error", { message: inventory.libraryError })}
    </div>
  )
}

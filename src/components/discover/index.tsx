import { startTransition, useCallback, useEffect, useState } from "react"
import { useAtomValue, useSetAtom } from "jotai"
import { useTranslation } from "react-i18next"
import {
  coreInventoryAtom,
  customSourcesRevisionAtom,
} from "../../jotai/inventory/atoms"
import { githubTokenAtom } from "../../jotai/settings/atoms"
import {
  DiscoveredRepo,
  invokeAddCustomSource,
  invokeDiscoverCoreRepos,
  invokeListCustomSources,
} from "../../utils/invokes"
import { Link } from "../link"
import "./index.css"

type DiscoverProps = {
  /** `owner/repo` of a core whose forks should be listed. */
  repo?: string | null
  /** Words to search GitHub for, e.g. the platform id. */
  terms: string[]
  /** Start searching straight away. */
  autoStart?: boolean
}

/** Finds forks and other GitHub repos with Pocket core releases. */
export const Discover = ({ repo = null, terms, autoStart = false }: DiscoverProps) => {
  const { t } = useTranslation("discover")
  const inventory = useAtomValue(coreInventoryAtom)
  const githubToken = useAtomValue(githubTokenAtom)
  const bumpSources = useSetAtom(customSourcesRevisionAtom)
  const [state, setState] = useState<
    | { kind: "idle" }
    | { kind: "loading" }
    | { kind: "error"; message: string }
    | {
        kind: "done"
        repos: DiscoveredRepo[]
        unchecked: number
        warning: string | null
      }
  >({ kind: "idle" })
  const [added, setAdded] = useState<Set<string>>(new Set())

  const search = useCallback(
    async (force = false) => {
      setState({ kind: "loading" })
      try {
        const sources = await invokeListCustomSources()
        const known = [
          ...inventory.cores.data
            .filter((c) => !c.source)
            .map((c) => `${c.repository.owner}/${c.repository.name}`),
          ...sources.map((s) => s.value),
        ]
        const result = await invokeDiscoverCoreRepos({
          repo,
          terms,
          exclude: known,
          githubToken: githubToken.value,
          force,
        })
        setState({ kind: "done", ...result })
      } catch (err) {
        setState({ kind: "error", message: String(err) })
      }
    },
    [repo, terms, inventory, githubToken]
  )

  useEffect(() => {
    if (autoStart) search()
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [autoStart, repo, terms.join(",")])

  const onAdd = useCallback(
    async (r: DiscoveredRepo) => {
      await invokeAddCustomSource("github", r.fullName, r.prerelease)
      setAdded((a) => new Set(a).add(r.fullName))
      startTransition(() => bumpSources((n) => n + 1))
    },
    [bumpSources]
  )

  return (
    <div className="discover">
      {state.kind === "idle" && (
        <button className="button--primary" onClick={() => search()}>
          {t("search")}
        </button>
      )}
      {state.kind === "loading" && (
        <div className="discover__status">{t("searching")}</div>
      )}
      {state.kind === "error" && (
        <div className="discover__error">{state.message}</div>
      )}
      {state.kind === "done" && (
        <>
          {state.warning && (
            <div className="discover__error">{state.warning}</div>
          )}
          {state.repos.length === 0 ? (
            <div className="discover__status">{t("none_found")}</div>
          ) : (
            <ul className="discover__list">
              {state.repos.map((r) => (
                <li key={r.fullName} className="discover__item">
                  <div className="discover__item-main">
                    <div className="discover__item-title">
                      <Link href={`https://github.com/${r.fullName}`}>
                        {r.fullName}
                      </Link>
                      {r.foundBy === "fork" && (
                        <span className="discover__tag">{t("fork")}</span>
                      )}
                      {r.prerelease && (
                        <span className="discover__tag discover__tag--warn">
                          {t("prerelease")}
                        </span>
                      )}
                    </div>
                    {r.description && (
                      <div className="discover__desc">{r.description}</div>
                    )}
                    <div className="discover__meta">
                      {t("release", {
                        name: r.releaseName ?? "",
                        date: r.releaseDate ?? "",
                      })}
                      {" · ★ "}
                      {r.stars}
                    </div>
                  </div>
                  {added.has(r.fullName) ? (
                    <span className="discover__added">{t("added")}</span>
                  ) : (
                    <button onClick={() => onAdd(r)}>{t("add")}</button>
                  )}
                </li>
              ))}
            </ul>
          )}
          <div className="discover__footer">
            {state.unchecked > 0 && (
              <span>{t("unchecked", { count: state.unchecked })}</span>
            )}
            <button onClick={() => search(true)}>{t("search_again")}</button>
          </div>
          <div className="discover__note">{t("note")}</div>
        </>
      )}
    </div>
  )
}

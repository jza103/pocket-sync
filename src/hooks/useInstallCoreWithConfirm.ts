import { useCallback } from "react"
import { emit } from "../host/event"
import { githubTokenAtom } from "../jotai/settings/atoms"
import { useAtomValue } from "jotai"

export const useInstallCoreWithConfirm = () => {
  const githubToken = useAtomValue(githubTokenAtom)

  const installCore = useCallback(
    async (coreName: string, zipUrl: string) => {
      emit("install-core", {
        core_name: coreName,
        zip_url: zipUrl,
        github_token: githubToken.value,
      })
    },
    [githubToken]
  )

  return { installCore }
}

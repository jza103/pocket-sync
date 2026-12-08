import React, { useEffect, useState } from "react"
import ReactDOM from "react-dom/client"
import { App } from "./app"
import "./style.css"
import { installPolyfills } from "./polyfills"
import { I18nProvider } from "./i18n"
import { Disconnections } from "./components/disconnections"
import { error } from "./host/log"
import { getDefaultStore, Provider } from "jotai"
import { initGlobalFSEvents } from "./jotai/fileSystem/atoms"
import { emit, initHost, onConnectionLost } from "./host/transport"

installPolyfills()

window.addEventListener("error", (event) => {
  error(`${event.message}`)
})

const jotaiStore = getDefaultStore()

// Shown when the Pocket Manager exe that serves this page has been closed.
const ConnectionLost = () => {
  const [lost, setLost] = useState(false)
  useEffect(() => {
    const off = onConnectionLost(() => setLost(true))
    return () => {
      off()
    }
  }, [])
  if (!lost) return null
  return (
    <div className="connection-lost">
      <div>
        <h2>{"Pocket Manager has closed"}</h2>
        <p>{"Start PocketManager.exe again to keep going. You can close this window."}</p>
      </div>
    </div>
  )
}

const MainWindow = () => {
  return (
    <Provider store={jotaiStore}>
      <App />
      <Disconnections />
      <ConnectionLost />
    </Provider>
  )
}

const root = ReactDOM.createRoot(
  document.getElementById("root") as HTMLElement
)

initHost()
  .then(() => {
    initGlobalFSEvents()
    // If a previous window was closed while the backend was waiting for an
    // answer (e.g. an install confirmation), answer "no" so it isn't stuck.
    emit("install-confirmation", {
      type: "InstallConfirmation",
      paths: [],
      handle_moved_files: false,
      allow: false,
    })
    emit("replace-confirm-response", {
      type: "ReplaceConfirmation",
      allow: false,
    })
    root.render(
      <React.StrictMode>
        <I18nProvider>
          <MainWindow />
        </I18nProvider>
      </React.StrictMode>
    )
  })
  .catch((err) => {
    console.error(err)
    root.render(
      <div className="connection-lost">
        <div>
          <h2>{"Can't reach Pocket Manager"}</h2>
          <p>
            {
              "Open this app by running PocketManager.exe; it opens this window for you."
            }
          </p>
        </div>
      </div>
    )
  })

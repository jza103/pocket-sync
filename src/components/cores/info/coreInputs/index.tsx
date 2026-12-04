import { ReactElement, Suspense, useMemo, useState } from "react"
import {
  ListPresetInputsSelectorFamily,
  PresetInputSelectorFamily,
} from "../../../../jotai/input/selectors"
import { InputKey } from "../../../../types"
import { Modal } from "../../../modal"
import { useTranslation } from "react-i18next"
import { useAtomValue } from "jotai"

// The 3D Pocket that used to show these has been replaced by a plain list.
const KEY_LABELS: { [k in InputKey]: string } = {
  pad_btn_a: "A",
  pad_btn_b: "B",
  pad_btn_x: "X",
  pad_btn_y: "Y",
  pad_trig_l: "L",
  pad_trig_r: "R",
  pad_btn_start: "Start",
  pad_btn_select: "Select",
}

const KEY_ORDER = Object.keys(KEY_LABELS) as InputKey[]

export const CoreInputs = ({
  coreName,
  onClose,
}: {
  coreName: string
  onClose: () => void
  platformId: string
}) => {
  const { t } = useTranslation("core_info")
  const presetInputList = useAtomValue(ListPresetInputsSelectorFamily(coreName))
  const [chosenInput, setChosenInput] = useState("core")

  return (
    <Modal>
      {presetInputList.length > 0 && (
        <select
          style={{ fontSize: "1.5rem" }}
          onChange={({ target }) => setChosenInput(target.value)}
          value={chosenInput}
        >
          <option value={"core"}>{t("modal.input_core")}</option>
          {presetInputList.map((fileName) => (
            <option key={fileName} value={fileName}>
              {fileName}
            </option>
          ))}
        </select>
      )}
      <Suspense fallback={null}>
        <GetInputFile coreName={coreName} filePath={chosenInput}>
          {(inputMappings) => (
            <table className="core-inputs__table">
              <tbody>
                {[...inputMappings]
                  .sort(
                    (a, b) => KEY_ORDER.indexOf(a.key) - KEY_ORDER.indexOf(b.key)
                  )
                  .map((mapping) => (
                    <tr key={mapping.key}>
                      <th>{KEY_LABELS[mapping.key] ?? mapping.key}</th>
                      <td>{mapping.name}</td>
                    </tr>
                  ))}
              </tbody>
            </table>
          )}
        </GetInputFile>
      </Suspense>

      <button onClick={onClose}>{t("modal.close")}</button>
    </Modal>
  )
}

const GetInputFile = ({
  coreName,
  filePath,
  children,
}: {
  coreName: string
  filePath: "core" | string
  children: (
    inputMappings: {
      id: string | number
      name: string
      key: InputKey
    }[]
  ) => ReactElement
}) => {
  const presetInput = useAtomValue(
    PresetInputSelectorFamily({ coreName, filePath })
  )

  const inputMappings = useMemo(() => {
    const defaultController = presetInput.input.controllers?.find(
      ({ type }) => type === "default"
    )
    if (!defaultController) return []
    return defaultController.mappings
  }, [presetInput])

  return children(inputMappings)
}

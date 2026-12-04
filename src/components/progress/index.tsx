import { useTranslation } from "react-i18next"
import "./index.css"

type ProgressProps = {
  percent: number
  message?: string | null
  remainingTime?: string
  speed?: string
}

export const Progress = ({
  percent,
  message,
  remainingTime,
  speed,
}: ProgressProps) => {
  const { t } = useTranslation("progress")

  return (
    <div className="progress">
      <progress className="progress__bar" value={percent} max={100} />
      {message && <div className="progress__message">{message}</div>}
      {remainingTime && (
        <div
          style={{
            display: "flex",
            justifyContent: "space-between",
            width: "100%",
          }}
        >
          <div>{t("remaining_time", { remainingTime })}</div>
          {speed && <div>{t("speed", { speed })}</div>}
        </div>
      )}
    </div>
  )
}

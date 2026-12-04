import "./index.css"

/** A simple drawing of the Pocket for the start screen (replaces the 3D model). */
export const PocketPicture = () => (
  <div className="pocket-picture" aria-hidden="true">
    <svg viewBox="0 0 200 330" role="img">
      <rect className="pocket-picture__body" x="10" y="10" width="180" height="310" rx="14" />
      <rect className="pocket-picture__glass" x="24" y="24" width="152" height="140" rx="6" />
      <rect className="pocket-picture__screen" x="38" y="36" width="124" height="112" rx="2" />
      <circle className="pocket-picture__button" cx="150" cy="215" r="11" />
      <circle className="pocket-picture__button" cx="124" cy="238" r="11" />
      <path
        className="pocket-picture__dpad"
        d="M48 205h14v14h14v14h-14v14h-14v-14h-14v-14h14z"
      />
      <rect className="pocket-picture__small" x="70" y="282" width="20" height="6" rx="3" />
      <rect className="pocket-picture__small" x="110" y="282" width="20" height="6" rx="3" />
    </svg>
  </div>
)

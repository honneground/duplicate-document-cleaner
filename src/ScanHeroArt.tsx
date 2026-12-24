type ScanHeroArtProps = {
  compare: boolean;
};

const DUP_BLOB_PATH =
  "M227.7,132.0 C229.4,137.8 230.9,144.1 231.3,150.6 C231.7,157.0 230.9,163.6 228.5,169.6 C226.2,175.7 222.3,181.0 217.3,185.2 C212.3,189.4 206.4,192.5 200.4,194.6 C194.4,196.8 188.5,198.2 183.0,199.6 C177.6,201.0 172.5,202.5 167.5,204.4 C162.5,206.3 157.6,208.5 152.3,210.6 C146.9,212.6 141.2,214.4 135.3,215.2 C129.3,215.9 123.2,215.6 117.3,214.1 C111.4,212.7 105.9,210.1 100.8,206.8 C95.7,203.6 91.1,199.7 86.7,195.7 C82.3,191.6 78.1,187.3 74.2,182.7 C70.2,178.2 66.5,173.2 63.7,167.8 C60.8,162.3 58.8,156.4 58.1,150.3 C57.4,144.1 58.0,137.9 59.7,132.0 C61.4,126.1 64.1,120.6 67.0,115.6 C69.8,110.6 72.6,106.0 75.1,101.3 C77.5,96.6 79.4,91.8 81.4,86.5 C83.3,81.2 85.2,75.5 88.0,69.8 C90.7,64.1 94.3,58.6 99.0,54.1 C103.7,49.7 109.4,46.4 115.6,44.6 C121.8,42.9 128.4,42.7 134.7,43.5 C141.0,44.3 147.1,46.1 152.8,48.1 C158.5,50.1 163.9,52.2 169.2,54.4 C174.5,56.5 179.7,58.7 184.8,61.3 C189.9,63.9 194.8,67.0 199.1,70.8 C203.4,74.6 207.1,79.1 210.1,84.0 C213.0,88.9 215.3,94.2 217.1,99.4 C219.0,104.7 220.7,110.0 222.4,115.3 C224.2,120.7 226.0,126.2 227.7,132.0 Z";

const DUP_BURST_PATH =
  "M354.0,62.0 C351.0,64.6 348.0,66.4 347.6,68.6 C347.2,70.8 349.4,73.6 351.3,77.0 C353.3,80.5 354.6,84.4 353.1,86.9 C351.7,89.4 347.7,90.3 343.7,90.3 C339.7,90.3 336.3,89.8 334.6,91.3 C332.9,92.7 332.7,96.2 332.0,100.1 C331.3,104.0 329.8,107.8 327.0,108.8 C324.3,109.8 320.7,107.9 317.6,105.3 C314.6,102.8 312.2,100.2 310.0,100.2 C307.8,100.2 305.4,102.8 302.4,105.3 C299.3,107.9 295.7,109.8 293.0,108.8 C290.2,107.8 288.7,104.0 288.0,100.1 C287.3,96.2 287.1,92.7 285.4,91.3 C283.7,89.8 280.3,90.3 276.3,90.3 C272.3,90.3 268.3,89.4 266.9,86.9 C265.4,84.4 266.7,80.5 268.7,77.0 C270.6,73.6 272.8,70.8 272.4,68.6 C272.0,66.4 269.0,64.6 266.0,62.0 C263.0,59.4 260.5,56.2 261.0,53.4 C261.5,50.5 264.9,48.3 268.7,47.0 C272.4,45.6 275.8,44.8 276.9,42.9 C278.0,41.0 277.0,37.6 276.3,33.7 C275.6,29.8 275.8,25.7 278.0,23.9 C280.2,22.0 284.3,22.5 288.0,23.9 C291.7,25.2 294.8,26.9 296.9,26.1 C299.0,25.3 300.4,22.1 302.4,18.7 C304.4,15.2 307.1,12.2 310.0,12.2 C312.9,12.2 315.6,15.2 317.6,18.7 C319.6,22.1 321.0,25.3 323.1,26.1 C325.2,26.9 328.3,25.2 332.0,23.9 C335.7,22.5 339.8,22.0 342.0,23.9 C344.2,25.7 344.4,29.8 343.7,33.7 C343.0,37.6 342.0,41.0 343.1,42.9 C344.2,44.8 347.6,45.6 351.3,47.0 C355.1,48.3 358.5,50.5 359.0,53.4 C359.5,56.2 357.0,59.4 354.0,62.0 Z";

const CMP_CLOVER_PATH =
  "M333.5,138.0 C333.5,142.8 334.6,147.8 335.7,153.5 C336.8,159.2 337.9,165.7 337.1,172.1 C336.4,178.6 333.7,184.8 329.3,189.3 C324.8,193.7 318.6,196.4 312.1,197.1 C305.7,197.9 299.2,196.8 293.5,195.7 C287.8,194.6 282.8,193.5 278.0,193.5 C273.2,193.5 268.2,194.6 262.5,195.7 C256.8,196.8 250.3,197.9 243.9,197.1 C237.4,196.4 231.2,193.7 226.7,189.3 C222.3,184.8 219.6,178.6 218.9,172.1 C218.1,165.7 219.2,159.2 220.3,153.5 C221.4,147.8 222.5,142.8 222.5,138.0 C222.5,133.2 221.4,128.2 220.3,122.5 C219.2,116.8 218.1,110.3 218.9,103.9 C219.6,97.4 222.3,91.2 226.7,86.7 C231.2,82.3 237.4,79.6 243.9,78.9 C250.3,78.1 256.8,79.2 262.5,80.3 C268.2,81.4 273.2,82.5 278.0,82.5 C282.8,82.5 287.8,81.4 293.5,80.3 C299.2,79.2 305.7,78.1 312.1,78.9 C318.6,79.6 324.8,82.3 329.3,86.7 C333.7,91.2 336.4,97.4 337.1,103.9 C337.9,110.3 336.8,116.8 335.7,122.5 C334.6,128.2 333.5,133.2 333.5,138.0 Z";

const CMP_BURST_PATH =
  "M360.0,56.0 C357.1,58.4 354.3,60.2 353.9,62.3 C353.6,64.4 355.6,67.1 357.5,70.4 C359.3,73.6 360.5,77.4 359.1,79.8 C357.8,82.1 354.0,83.0 350.2,83.0 C346.4,83.0 343.1,82.6 341.5,84.0 C339.8,85.3 339.7,88.7 339.0,92.4 C338.3,96.1 336.8,99.7 334.2,100.6 C331.6,101.6 328.2,99.8 325.3,97.4 C322.4,95.0 320.1,92.5 318.0,92.5 C315.9,92.5 313.6,95.0 310.7,97.4 C307.8,99.8 304.4,101.6 301.8,100.6 C299.2,99.7 297.7,96.1 297.0,92.4 C296.3,88.7 296.2,85.3 294.5,84.0 C292.9,82.6 289.6,83.0 285.8,83.0 C282.0,83.0 278.2,82.1 276.9,79.8 C275.5,77.4 276.7,73.6 278.5,70.4 C280.4,67.1 282.4,64.4 282.1,62.3 C281.7,60.2 278.9,58.4 276.0,56.0 C273.1,53.6 270.7,50.5 271.2,47.8 C271.7,45.0 275.0,42.9 278.5,41.6 C282.1,40.3 285.3,39.6 286.4,37.8 C287.5,35.9 286.5,32.7 285.8,29.0 C285.2,25.3 285.4,21.4 287.5,19.6 C289.6,17.8 293.4,18.4 297.0,19.6 C300.6,20.9 303.5,22.4 305.5,21.7 C307.5,21.0 308.8,17.9 310.7,14.6 C312.6,11.4 315.2,8.5 318.0,8.5 C320.8,8.5 323.4,11.4 325.3,14.6 C327.2,17.9 328.5,21.0 330.5,21.7 C332.5,22.4 335.4,20.9 339.0,19.6 C342.6,18.4 346.4,17.8 348.5,19.6 C350.6,21.4 350.8,25.3 350.2,29.0 C349.5,32.7 348.5,35.9 349.6,37.7 C350.7,39.6 353.9,40.3 357.5,41.6 C361.0,42.9 364.3,45.0 364.8,47.8 C365.3,50.5 362.9,53.6 360.0,56.0 Z";

/** Distinct Material 3 Expressive editorial hero illustrations for Duplicate Document Cleaner. */
export function ScanHeroArt({ compare }: ScanHeroArtProps) {
  if (compare) {
    return (
      <svg className="hero-svg" viewBox="0 0 380 230" fill="none" aria-hidden="true">
        <g className="hero-blob-group">
          {/* Left tall rounded Library archive panel with stacked bound documents */}
          <rect x="34" y="28" width="132" height="174" rx="36" fill="var(--hero-blob-bg)" />

          {/* Back stacked document card */}
          <g transform="translate(94 114) rotate(-9)">
            <rect x="-32" y="-44" width="64" height="84" rx="11" fill="var(--hero-back-card)" />
            <rect x="-20" y="-26" width="40" height="6.5" rx="3.25" fill="var(--hero-back-peak)" />
            <rect x="-20" y="-12" width="32" height="6.5" rx="3.25" fill="var(--hero-back-peak)" fillOpacity="0.7" />
          </g>

          {/* Front crisp master document card */}
          <g transform="translate(106 118) rotate(5)">
            <path
              d="M-21 -44 H14 L32 -26 V32 A11 11 0 0 1 21 43 H-21 A11 11 0 0 1 -32 32 V-33 A11 11 0 0 1 -21 -44 Z"
              fill="#F7FAFF"
            />
            <path d="M14 -44 V-30 A4 4 0 0 0 18 -26 H32 Z" fill="#8FB8FF" />
            <rect x="-20" y="-16" width="24" height="7.5" rx="3.75" fill="#FFAC58" />
            <rect x="-20" y="0" width="40" height="6.5" rx="3.25" fill="#1E56B5" />
            <rect x="-20" y="13" width="32" height="6.5" rx="3.25" fill="#1E56B5" fillOpacity="0.68" />
            <rect x="-20" y="26" width="22" height="6" rx="3" fill="#1E56B5" fillOpacity="0.4" />
          </g>

          {/* Right organic clover chamber with chamfered target document */}
          <path d={CMP_CLOVER_PATH} fill="var(--hero-chamber-bg)" />
          <g transform="translate(278 138) rotate(8)">
            <path
              d="M-20 -38 H12 L32 -18 V26 A12 12 0 0 1 20 38 H-20 A12 12 0 0 1 -32 26 V-26 A12 12 0 0 1 -20 -38 Z"
              fill="#F7FAFF"
            />
            <path d="M12 -38 V-22 A4 4 0 0 0 16 -18 H32 Z" fill="#8FB8FF" />
            <rect x="-20" y="-12" width="22" height="7" rx="3.5" fill="#FFAC58" />
            <rect x="-20" y="2" width="40" height="6.5" rx="3.25" fill="#1E56B5" />
            <rect x="-20" y="14" width="30" height="6.5" rx="3.25" fill="#1E56B5" fillOpacity="0.58" />
          </g>

          <rect
            x="180"
            y="182"
            width="34"
            height="12"
            rx="6"
            fill="var(--md-sys-color-tertiary)"
            transform="rotate(-7 197 188)"
          />
          <circle cx="204" cy="40" r="8" fill="var(--md-sys-color-primary)" />
        </g>

        <g className="hero-bridge-group">
          <rect x="148" y="98" width="76" height="34" rx="17" fill="var(--md-sys-color-primary)" />
          <path
            d="M170 108 H202 M196.5 104 L202 108 L196.5 112 M202 122 H170 M175.5 118 L170 122 L175.5 126"
            stroke="var(--md-sys-color-on-primary)"
            strokeWidth="2.6"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
        </g>

        <g className="hero-badge-group">
          <path d={CMP_BURST_PATH} fill="var(--hero-badge-compare-bg)" />
          <g transform="translate(318 56)">
            <path
              d="M0 -19 L17 -11 V3 C17 13 9 20 0 24 C-9 20 -17 13 -17 3 V-11 Z"
              fill="var(--hero-badge-ink)"
            />
            <path
              d="M-6.5 2 L-2 6.5 L7.5 -3.5"
              stroke="var(--hero-badge-compare-bg)"
              strokeWidth="4"
              strokeLinecap="round"
              strokeLinejoin="round"
            />
          </g>
        </g>
      </svg>
    );
  }

  return (
    <svg className="hero-svg" viewBox="0 0 380 230" fill="none" aria-hidden="true">
      <defs>
        <clipPath id="hero-doc-dup-blob-clip">
          <path d={DUP_BLOB_PATH} />
        </clipPath>
      </defs>

      <g className="hero-blob-group">
        <path d={DUP_BLOB_PATH} fill="var(--hero-blob-bg)" />

        <g clipPath="url(#hero-doc-dup-blob-clip)">
          <g stroke="var(--hero-stripe-color)" strokeWidth="5.5" strokeLinecap="round">
            <line x1="46" y1="106" x2="86" y2="36" />
            <line x1="82" y1="126" x2="128" y2="42" />
            <line x1="138" y1="108" x2="178" y2="36" />
            <line x1="178" y1="130" x2="224" y2="50" />
            <line x1="196" y1="192" x2="238" y2="120" />
          </g>
          <path d="M40 180 Q142 156 244 182 L244 232 L40 232 Z" fill="var(--hero-ground-bg)" />
        </g>

        {/* Back tilted matching document page */}
        <g transform="translate(106 132) rotate(-14)">
          <rect x="-44" y="-54" width="88" height="108" rx="15" fill="var(--hero-back-card)" />
          <rect x="-26" y="-26" width="52" height="8.5" rx="4.25" fill="var(--hero-back-peak)" />
          <rect x="-26" y="-9" width="40" height="8.5" rx="4.25" fill="var(--hero-back-peak)" fillOpacity="0.72" />
          <rect x="-26" y="8" width="28" height="8.5" rx="4.25" fill="var(--hero-back-peak)" fillOpacity="0.48" />
        </g>

        {/* Front crisp document sheet with chamfered dog-ear fold */}
        <g transform="translate(194 114) rotate(7)">
          <path
            d="M-36 -58 H20 L48 -30 V44 A16 16 0 0 1 32 60 H-36 A16 16 0 0 1 -52 44 V-42 A16 16 0 0 1 -36 -58 Z"
            fill="#F7FAFF"
          />
          <path d="M20 -58 V-36 A6 6 0 0 0 26 -30 H48 Z" fill="#8FB8FF" />
          <rect x="-32" y="-22" width="34" height="11" rx="5.5" fill="#FFAC58" />
          <rect x="-32" y="2" width="60" height="10" rx="5" fill="#1E56B5" />
          <rect x="-32" y="20" width="48" height="10" rx="5" fill="#1E56B5" fillOpacity="0.68" />
          <rect x="-32" y="38" width="30" height="9" rx="4.5" fill="#1E56B5" fillOpacity="0.4" />
        </g>

        {/* Wide-spread geometric counterweights */}
        <rect
          x="32"
          y="38"
          width="34"
          height="14"
          rx="7"
          fill="var(--md-sys-color-primary)"
          transform="rotate(-24 49 45)"
        />
        <circle cx="34" cy="194" r="9" fill="var(--md-sys-color-tertiary)" />
        <path
          d="M324 148 Q326 172 350 174 Q326 176 324 200 Q322 176 298 174 Q322 172 324 148 Z"
          fill="var(--md-sys-color-primary)"
        />
      </g>

      {/* High-contrast upper-right coral 9-lobe burst badge with verified check */}
      <g className="hero-badge-group">
        <path d={DUP_BURST_PATH} fill="var(--hero-badge-bg)" />
        <g transform="translate(310 62)">
          <path
            d="M-14 1 L-4.5 10.5 L15 -10"
            stroke="var(--hero-badge-ink)"
            strokeWidth="6.5"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
        </g>
      </g>
    </svg>
  );
}

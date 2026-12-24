/** Clean rounded-square Royal Blue brand mark matching the Duplicate Document Cleaner icon. */
export function AppMark({ className }: { className?: string }) {
  return (
    <svg className={className} viewBox="0 0 512 512" aria-hidden="true">
      <rect x="28" y="28" width="456" height="456" rx="112" fill="#1E56B5" />
      <g transform="translate(256 258) scale(3.25)">
        <g transform="rotate(-14) translate(-12 -4)">
          <rect x="-34" y="-42" width="66" height="82" rx="11" fill="#C8DCFF" />
        </g>
        <g transform="rotate(8) translate(12 4)">
          <path
            d="M-24 -42 H14 L34 -22 V32 A10 10 0 0 1 24 42 H-24 A10 10 0 0 1 -34 32 V-32 A10 10 0 0 1 -24 -42 Z"
            fill="#F7FAFF"
          />
          <path d="M14 -42 V-26 A4 4 0 0 0 18 -22 H34 Z" fill="#8FB8FF" />
          <rect x="-20" y="-14" width="22" height="8" rx="4" fill="#FFAC58" />
          <rect x="-20" y="2" width="40" height="7" rx="3.5" fill="#1E56B5" />
          <rect x="-20" y="16" width="32" height="7" rx="3.5" fill="#1E56B5" fillOpacity="0.72" />
          <rect x="-20" y="29" width="20" height="6" rx="3" fill="#1E56B5" fillOpacity="0.45" />
        </g>
      </g>
    </svg>
  );
}

import type { ReactNode } from 'react';

function Svg({ children, size = 16 }: { children: ReactNode; size?: number }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth={1.5}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      {children}
    </svg>
  );
}

export type IconProps = { size?: number };

export const IconNew = ({ size }: IconProps) => (
  <Svg size={size}>
    <path d="M9.5 1.5H4a1 1 0 0 0-1 1v11a1 1 0 0 0 1 1h8a1 1 0 0 0 1-1V5z" />
    <path d="M9.5 1.5V5H13" />
    <path d="M8 7.5v4M6 9.5h4" />
  </Svg>
);

export const IconOpen = ({ size }: IconProps) => (
  <Svg size={size}>
    <path d="M1.5 4.5a1 1 0 0 1 1-1h3l1.5 2h6a1 1 0 0 1 1 1v6a1 1 0 0 1-1 1h-10a1 1 0 0 1-1-1z" />
  </Svg>
);

export const IconSave = ({ size }: IconProps) => (
  <Svg size={size}>
    <path d="M2 12.5V3.5a1 1 0 0 1 1-1h8l3 3v7a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1z" />
    <path d="M5 2.5v4h5v-4" />
    <path d="M5 13.5v-4h6v4" />
  </Svg>
);

export const IconProjectOpen = ({ size }: IconProps) => (
  <Svg size={size}>
    <path d="M1.5 4.5a1 1 0 0 1 1-1h3l1.5 2h6a1 1 0 0 1 1 1v6a1 1 0 0 1-1 1h-10a1 1 0 0 1-1-1z" />
    <path d="M8 7v4M6 9l2 2 2-2" />
  </Svg>
);

export const IconProjectSave = ({ size }: IconProps) => (
  <Svg size={size}>
    <path d="M9.5 1.5H4a1 1 0 0 0-1 1v11a1 1 0 0 0 1 1h8a1 1 0 0 0 1-1V5z" />
    <path d="M9.5 1.5V5H13" />
    <path d="M5.5 8h5M5.5 10h5M5.5 12h3" />
  </Svg>
);

export const IconExport = ({ size }: IconProps) => (
  <Svg size={size}>
    <rect x="1.5" y="3.5" width="13" height="10" rx="1" />
    <circle cx="5" cy="7" r="1" />
    <path d="M2 12l4-4 3 3 2-2 3 3" />
  </Svg>
);

export const IconPrint = ({ size }: IconProps) => (
  <Svg size={size}>
    <path d="M4.5 6V2.5h7V6" />
    <rect x="2.5" y="6" width="11" height="5" rx="1" />
    <path d="M4.5 11v2.5h7V11" />
    <circle cx="12" cy="8" r=".5" fill="currentColor" />
  </Svg>
);

export const IconText = ({ size }: IconProps) => (
  <Svg size={size}>
    <path d="M3 3h10M8 3v10M5.5 13h5" />
  </Svg>
);

export const IconQr = ({ size }: IconProps) => (
  <Svg size={size}>
    <rect x="2" y="2" width="4.5" height="4.5" />
    <rect x="9.5" y="2" width="4.5" height="4.5" />
    <rect x="2" y="9.5" width="4.5" height="4.5" />
    <path d="M9.5 9.5h2v2h-2zM12 12h2v2h-2z" />
  </Svg>
);

export const IconBarcode = ({ size }: IconProps) => (
  <Svg size={size}>
    <path d="M2 2v12M4 2v12M6.5 2v12M9 2v12M11.5 2v12M14 2v12" />
  </Svg>
);

export const IconDataMatrix = ({ size }: IconProps) => (
  <Svg size={size}>
    <rect x="2" y="2" width="12" height="12" rx="1" />
    <path d="M4.5 4.5h2v2h-2zM9.5 4.5h2v2h-2zM4.5 9.5h2v2h-2zM9.5 9.5h2v2h-2z" />
  </Svg>
);

export const IconImage = ({ size }: IconProps) => (
  <Svg size={size}>
    <rect x="1.5" y="2.5" width="13" height="11" rx="1" />
    <circle cx="5" cy="6" r="1.2" />
    <path d="M2 12l4-4 3 3 2-2 3 3" />
  </Svg>
);

export const IconTrash = ({ size }: IconProps) => (
  <Svg size={size}>
    <path d="M3 4.5h10M6 4.5V2.5h4v2M4.5 4.5l.5 9h6l.5-9M6.5 7v4M9.5 7v4" />
  </Svg>
);

export const IconCopy = ({ size }: IconProps) => (
  <Svg size={size}>
    <rect x="5" y="5" width="8.5" height="8.5" rx="1" />
    <path d="M11 5V3.5a1 1 0 0 0-1-1H3.5a1 1 0 0 0-1 1V10a1 1 0 0 0 1 1H5" />
  </Svg>
);

export const IconUp = ({ size }: IconProps) => (
  <Svg size={size}>
    <path d="M8 13V3M4 7l4-4 4 4" />
  </Svg>
);

export const IconDown = ({ size }: IconProps) => (
  <Svg size={size}>
    <path d="M8 3v10M4 9l4 4 4-4" />
  </Svg>
);

export const IconLayersUp = ({ size }: IconProps) => (
  <Svg size={size}>
    <path d="M4 8.5L8 4.5l4 4" />
    <path d="M4 13l4-4 4 4" />
  </Svg>
);

export const IconLayersDown = ({ size }: IconProps) => (
  <Svg size={size}>
    <path d="M4 3l4 4 4-4" />
    <path d="M4 7.5l4 4 4-4" />
  </Svg>
);

export const IconLayers = ({ size }: IconProps) => (
  <Svg size={size}>
    <path d="M8 2L2 5l6 3 6-3z" />
    <path d="M2 8l6 3 6-3" />
    <path d="M2 11l6 3 6-3" />
  </Svg>
);

export const IconTemplate = ({ size }: IconProps) => (
  <Svg size={size}>
    <rect x="2" y="2" width="5" height="5" rx="1" />
    <rect x="9" y="2" width="5" height="5" rx="1" />
    <rect x="2" y="9" width="5" height="5" rx="1" />
    <rect x="9" y="9" width="5" height="5" rx="1" />
  </Svg>
);

export const IconEye = ({ size }: IconProps) => (
  <Svg size={size}>
    <path d="M1.5 8s2.4-4.5 6.5-4.5S14.5 8 14.5 8 12.1 12.5 8 12.5 1.5 8 1.5 8z" />
    <circle cx="8" cy="8" r="2" />
  </Svg>
);

export const IconEyeOff = ({ size }: IconProps) => (
  <Svg size={size}>
    <path d="M2 3l12 10" />
    <path d="M6.3 4.1A6.6 6.6 0 0 1 8 3.5c4.1 0 6.5 4.5 6.5 4.5a11 11 0 0 1-2.6 3" />
    <path d="M4.2 5.4A11.6 11.6 0 0 0 1.5 8S3.9 12.5 8 12.5c1 0 1.9-.3 2.7-.7" />
  </Svg>
);

export const IconLock = ({ size }: IconProps) => (
  <Svg size={size}>
    <rect x="3.5" y="7" width="9" height="7" rx="1" />
    <path d="M5.5 7V5a2.5 2.5 0 0 1 5 0v2" />
  </Svg>
);

export const IconUnlock = ({ size }: IconProps) => (
  <Svg size={size}>
    <rect x="3.5" y="7" width="9" height="7" rx="1" />
    <path d="M5.5 7V5a2.5 2.5 0 0 1 4.8-1" />
  </Svg>
);

export const IconGrip = ({ size }: IconProps) => (
  <Svg size={size}>
    <circle cx="6" cy="4" r=".9" fill="currentColor" stroke="none" />
    <circle cx="10" cy="4" r=".9" fill="currentColor" stroke="none" />
    <circle cx="6" cy="8" r=".9" fill="currentColor" stroke="none" />
    <circle cx="10" cy="8" r=".9" fill="currentColor" stroke="none" />
    <circle cx="6" cy="12" r=".9" fill="currentColor" stroke="none" />
    <circle cx="10" cy="12" r=".9" fill="currentColor" stroke="none" />
  </Svg>
);

export const IconDate = ({ size }: IconProps) => (
  <Svg size={size}>
    <rect x="2" y="3.5" width="12" height="10.5" rx="1" />
    <path d="M2 6.5h12M5.5 2v3M10.5 2v3" />
    <path d="M5 9h1.5M9.5 9H11M5 11.5h1.5M9.5 11.5H11" />
  </Svg>
);

export const IconSerial = ({ size }: IconProps) => (
  <Svg size={size}>
    <path d="M5.5 2.5 4 13.5M12 2.5 10.5 13.5M2 6h12M1.5 10h12" />
  </Svg>
);

export const IconTable = ({ size }: IconProps) => (
  <Svg size={size}>
    <rect x="1.5" y="2.5" width="13" height="11" rx="1" />
    <path d="M1.5 6h13M1.5 9.5h13M6 2.5v11M10.5 2.5v11" />
  </Svg>
);

export const IconGraph = ({ size }: IconProps) => (
  <Svg size={size}>
    <path d="M2 13.5h12" />
    <path d="M3.5 11V7M7 11V4M10.5 11V8.5M14 11V2.5" />
  </Svg>
);

export const IconMaterial = ({ size }: IconProps) => (
  <Svg size={size}>
    <rect x="2" y="2" width="12" height="12" rx="2" />
    <path d="M2 6h12M6 2v12" />
  </Svg>
);

export const IconBind = ({ size }: IconProps) => (
  <Svg size={size}>
    <path d="M6.5 9.5 9.5 6.5" />
    <path d="M7.5 4.5 9 3a2.8 2.8 0 0 1 4 4l-1.5 1.5" />
    <path d="M8.5 11.5 7 13a2.8 2.8 0 0 1-4-4l1.5-1.5" />
  </Svg>
);

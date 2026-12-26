// Bootstrap edits only this block. Everything below it is yours to change.
const generatedIdentity = {
  "name": "earbeat",
  "strapline": "Heart rate from your AirPods",
  "description": "Live heart rate from your AirPods Pro 3, in the Mac menu bar and the terminal",
  "repoUrl": "https://github.com/amxv/earbeat",
  "footerText": "Live heart rate from your AirPods Pro 3. Not affiliated with Apple, and not a medical device.",
  "installCommand": "curl -fsSL https://earbeat.ashray.xyz/install.sh | sh"
} as const;

export const siteConfig = {
  name: generatedIdentity.name,
  strapline: generatedIdentity.strapline,
  description: generatedIdentity.description,
  repoUrl: generatedIdentity.repoUrl,
  installCommand: generatedIdentity.installCommand,
  logoHref: "/favicon.svg",
  accentColor: "#c4221a",
  accentColorDark: "#ff7a6b",
  footerSections: [
    {
      title: generatedIdentity.name,
      text: generatedIdentity.footerText
    },
    {
      title: "Install",
      text: generatedIdentity.installCommand
    },
    {
      title: "Repository",
      linkPrefix: "Source: ",
      linkHref: generatedIdentity.repoUrl,
      linkLabel: generatedIdentity.repoUrl.replace("https://", "")
    }
  ]
} as const;

// Every docs page names one of these as its category.
export const docCategories = ["Start", "Use", "Reference"] as const;

export const primaryNav = [
  { href: "/docs", label: "Docs" },
  { href: siteConfig.repoUrl, label: "GitHub", external: true }
];

import type { Metadata } from "next";
import { TooltipProvider } from "@/src/components/ui/tooltip";
import "./globals.css";

export const metadata: Metadata = {
  title: "Forest Download — Private YouTube Downloader",
  description: "A private desktop downloader for videos you own or have permission to save.",
  icons: {
    icon: [
      { url: "/icon.png", type: "image/png" },
      { url: "/favicon.ico", sizes: "any" },
    ],
    apple: "/apple-icon.png",
  },
};

export default function RootLayout({ children }: Readonly<{ children: React.ReactNode }>) {
  return (
    <html lang="en" className="dark">
      <body>
        <TooltipProvider delayDuration={200}>{children}</TooltipProvider>
      </body>
    </html>
  );
}

import type { Metadata } from "next";
import "./globals.css";

export const metadata: Metadata = {
  title: "Axle",
  description: "Documentation for the Axle programming language",
};

export default function RootLayout({ children }: LayoutProps<"/">) {
  return (
    <html lang="en">
      <body className="min-h-screen bg-white font-sans text-slate-900 antialiased">
        {children}
      </body>
    </html>
  );
}

export const metadata = { title: 'XT Next Fixture', description: 'P21 Next.js compat fixture' };
export default function RootLayout({ children }) {
  return (
    <html lang="zh-CN">
      <body>{children}</body>
    </html>
  );
}

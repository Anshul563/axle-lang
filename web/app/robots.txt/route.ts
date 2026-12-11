export function GET(request: Request) {
  const origin = new URL(request.url).origin;
  const content = `User-agent: *
Allow: /

Sitemap: ${origin}/sitemap.xml
`;
  return new Response(content, {
    headers: {
      "Cache-Control": "public, max-age=3600",
      "Content-Type": "text/plain; charset=utf-8",
    },
  });
}

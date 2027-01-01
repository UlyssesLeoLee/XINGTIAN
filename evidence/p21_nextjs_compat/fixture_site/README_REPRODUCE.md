# Fixture reproduction (not part of delivery workspace)

Requires Node.js >= 20.9 (measured on Node v22.23.4). Run outside F:/XINGTIAN or in an isolated temp dir.

```bash
npm ci
npm run build            # Turbopack
npm run start -- -H 127.0.0.1 -p 3123
# Or webpack variant in a separate directory:/nnpm run build:webpack   # next build --webpack
```

Exact versions: next 16.5.3, react 19.3.1, react-dom 19.3.1. App Router routes: `/` and `/about`.

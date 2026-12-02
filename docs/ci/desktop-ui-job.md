# CI-задание desktop-ui (не применено)

GitHub-приложение Lor не может менять `.github/workflows/` (нет права Workflows). Это задание нужно добавить в `.github/workflows/ci.yml` вручную (веб-редактор GitHub или свой git):

```diff
diff --git a/.github/workflows/ci.yml b/.github/workflows/ci.yml
index a645415..755934b 100644
--- a/.github/workflows/ci.yml
+++ b/.github/workflows/ci.yml
@@ -59,11 +59,40 @@ jobs:
       - uses: actions/setup-node@v4
         with:
           node-version: 22
-      - run: node --test apps/desktop/ui/tests/*.test.js
+      - run: node --test apps/desktop/ui/tests/legacy/*.test.js
+      # the app embeds apps/desktop/ui/dist (without it build.rs writes a legacy-only placeholder)
+      - run: npm ci && npm run build
+        working-directory: apps/desktop/ui
       - run: cargo build -p lh-desktop
       - run: cargo clippy -p lh-desktop --all-targets -- -D warnings
       - run: cargo test -p lh-desktop
 
+  desktop-ui:
+    runs-on: ubuntu-latest
+    defaults:
+      run:
+        working-directory: apps/desktop/ui
+    steps:
+      - uses: actions/checkout@v4
+      - uses: actions/setup-node@v4
+        with:
+          node-version: 22
+          cache: npm
+          cache-dependency-path: apps/desktop/ui/package-lock.json
+      - run: npm ci
+      - run: npm run lint
+      - run: npm test
+      # build = token check (stale tokens.css or failed contrast fails it) + tsc + vite
+      - run: npm run build
+      - run: npx playwright install --with-deps webkit
+      - run: npm run test:e2e
+      - uses: actions/upload-artifact@v4
+        if: always()
+        with:
+          name: desktop-ui-screenshots
+          path: apps/desktop/ui/test-results/
+          if-no-files-found: ignore
+
   openspec:
     runs-on: ubuntu-latest
     steps:
```

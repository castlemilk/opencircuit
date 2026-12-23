# Deploying the site

The site's address is https://opencircuit.beneb.systems. It is a set of plain files on Cloudflare: a Worker called `opencircuit-site` with no code in it, only the files from `dist/site`. Nothing runs on a server, so everything on it works in the visitor's own browser.

Merging to `main` does not deploy. Someone does it on purpose, with the steps below.

## What goes up

`node scripts/build-site.mjs` puts it together from `web/`:

| Address | Page |
|---|---|
| `/` | The landing page (`web/landing.html`) |
| `/studio` | The browser studio (`web/index.html`) |
| `/studio-features`, `/components`, `/spec`, `/docs`, `/mcp` | The pages of the same names |
| `/_/<version>/` | Every script, style, picture and engine the pages load |

- `<version>` is worked out from the files themselves. Browsers keep that folder for a year, and a changed file gives it a new name. Pages are checked for a new version on every visit.
- The script stops if any address in a page or a script leads nowhere.
- The local server, the design system's own sheets and anything that isn't used by a page are left out.
- The studio normally looks for an engine at `127.0.0.1:8080`. On the public site that is switched off, because it would make browsers ask visitors for access to their network. Adding `?local` to the studio's address switches it on again.

`node scripts/build-site.mjs --serve` shows the result at http://127.0.0.1:5180.

## Deploying

You need Node 22 or later, the Rust toolchain that `task web:setup` installs, and an account that can edit Workers in the Cloudflare account that holds `beneb.systems`.

```sh
git switch main && git pull
task web:build                 # both browser engines
node scripts/build-site.mjs    # dist/site
npx wrangler deploy --message "$(git rev-parse --short HEAD)"
```

`wrangler.jsonc` holds the settings. Cloudflare only takes the files that changed.

## Going back

```sh
npx wrangler deployments list
npx wrangler rollback <version ID>
```

It takes effect at once. The same buttons are in Cloudflare under **Workers & Pages > opencircuit-site > Deployments**.

## The address

`opencircuit.beneb.systems` is a custom domain of this Worker. It is connected once, after the first deploy, under **Workers & Pages > opencircuit-site > Settings > Domains & Routes > Add > Custom domain**. Cloudflare then adds one address record and a certificate for it, and later deploys keep it. If it says that the address is already in use, stop and find out by what. `beneb.systems`, `www.beneb.systems` and the domain's mail records belong to other things: nothing here touches them.

To take the site off that address, open **Workers & Pages > opencircuit-site > Settings > Domains & Routes** and remove it. That takes its record with it. Deleting the Worker removes the site altogether.

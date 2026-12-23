# Your own Kinlink relay

A small server that passes encrypted messages between you and your friends. It runs on **your** Cloudflare account. Only one of you needs one. Use an account on the free plan: on a paid one the relay doesn't stop at a daily limit, and requests can cost you money, also from strangers who know the address. It needs no storage bucket and no update feed.

As its host you can see your friends' IP addresses, device IDs and connection times. You can't read their messages.

**You don't need this folder to get a relay.** Kinlink can make one for you: **Settings > Connection > Own relay > Make my relay**. That is experimental: tested with a stand-in, not yet with the real Cloudflare. See [the guide](../docs/cloudflare-relay.md). What follows is for people who prefer to do it themselves.

## With a button

[![Deploy to Cloudflare](https://deploy.workers.cloudflare.com/button)](https://deploy.workers.cloudflare.com/?url=https://github.com/H4z305/Kinlink/tree/main/relay-worker)

You need a Cloudflare account and a GitHub or GitLab account, because Cloudflare puts a copy of this folder there.

1. Make a secret of 32 or more random letters and digits, for example in your password manager. Keep it.
2. Press the button, sign in, and paste the secret where it asks for `ADMIN_SECRET`.
3. When it's done, copy the address that ends in `workers.dev`.
4. In Kinlink open **Settings > Connection**, choose **Own relay**, open **I have a relay already**, enter the address and the secret, and press **Apply**.

From then on Kinlink adds a friend with one click after you pair.

## Without GitHub

Follow [the short guide](../docs/cloudflare-relay.md). Its second half uses three commands.

## For developers

`relay.js` is `index.ts` and its libraries in one file. It ships inside Kinlink, which uploads it. After a change run `node bundle.mjs`. `cloudflare-stub.mjs` stands in for Cloudflare in the tests.

## Keep your workers.dev name

Don't change it while you use the relay. Friends would lose the address, and if someone else took the old name, Kinlink would send them your admin secret with the next **Allow**.

## Remove it

Delete the Worker in the Cloudflare dashboard under **Workers & Pages**, and the copy in your GitHub account if you used the button.

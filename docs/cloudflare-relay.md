# Host your own Kinlink relay on Cloudflare

A relay passes encrypted messages between two PCs. If you host one, no one else's relay is involved. As the host you can see the IP addresses, device IDs and connection times of everyone who uses it. You can't read their messages. Cloudflare sees the same.

## The easy way: let Kinlink do it

**Experimental:** tested with a stand-in, not yet with the real Cloudflare. If it stops, nothing of yours is lost; you can set up a relay by hand or use the same Wi-Fi. The way by hand is [below](#by-hand).

You need a Cloudflare account on the free plan. No terminal, no code, no GitHub account.

**Does your account have a paid Workers plan?** Then a relay doesn't stop at a daily limit. Requests beyond the included ones cost money, also those of strangers who know the address. Use a free account, or set [spending limits](https://developers.cloudflare.com/billing/manage/spend-management/) at Cloudflare, one for Workers and one for Durable Objects. Cloudflare says that a limit can take effect late.

1. In setup choose **Own relay**, then **Make one for me**. Later you find it in **Settings > Connection**.
2. Read what will be created and press **Make my relay**. Your browser opens Cloudflare's page for a new token.
3. Sign in or create an account. Press **Continue to summary**, then **Create token**. The two permissions it needs are filled in: *Workers Scripts, Edit* and *Account Settings, Read*.
4. Copy the token and paste it into Kinlink. The rest happens by itself. A new address may need some time before it answers.
5. Press **Delete the token at Cloudflare**. Kinlink has forgotten it, and you don't need it again. Do this too if you stop halfway: the token works until you delete it.
6. Press **Invite a friend**. After you both compared the 10 digits, press **Allow this friend on my relay**.

It creates one Worker, whose name starts with `kinlink-relay-`, and a random `workers.dev` name if your account has none. It changes nothing else.

If your token works for several accounts, Kinlink asks which one. Account names can be the same, so compare the start of the account's ID with the address of your Cloudflare dashboard.

If something stops halfway, Kinlink says what to do. Trying again goes on from there and doesn't make a second relay. Your friends, your settings and your present connection stay as they are until the new relay has answered.

**Update or remove it** in **Settings > Connection**. Both ask for a new token, made the same way. Removing deletes the Worker and its list of devices. If Cloudflare's list doesn't name the relay, Kinlink removes nothing and asks you to look. Your `workers.dev` name stays.

**Don't change your `workers.dev` name in Cloudflare afterwards.** It is part of the relay's address, so your friends would lose the relay. Someone else might also be able to take the old name. Kinlink would then send them your admin secret the next time you press **Allow this friend on my relay**. If you have to change it, first press **Remove my relay**, then make a new one.

## By hand

This needs a terminal, [Node.js](https://nodejs.org) 22 or later, and the `relay-worker` folder from Kinlink's source code on GitHub. Kinlink does not update or remove a relay made this way.

1. Create an account at https://dash.cloudflare.com and open **Workers & Pages** once, so that you get your own `workers.dev` name. Use the free plan: a paid one can cost you money, see above.
2. In PowerShell, go to the `relay-worker` folder and run:

```powershell
npm ci
npx wrangler login
npx wrangler deploy
```

3. Set the admin secret. It decides who may add PCs. This makes a random one, stores it in Cloudflare and leaves it on your clipboard. Save it in your password manager.

```powershell
$r=New-Object byte[] 32; [Security.Cryptography.RandomNumberGenerator]::Create().GetBytes($r); $s=[Convert]::ToBase64String($r); Set-Clipboard $s; $s | npx wrangler secret put ADMIN_SECRET; Remove-Variable s,r
```

Never send the secret to anyone. Until it is set, nobody can change the list.

### Use it in Kinlink

1. Open **Settings > Connection**, choose **Own relay**, open **I have a relay already**, enter the address that `deploy` printed and the admin secret, and press **Apply**. Kinlink tests both and allows this PC.
2. Create an invite and send it to your friend. It carries the address, so they only approve it.
3. Compare the 10 digits aloud and accept.
4. Press **Allow this friend on my relay**.

When you remove a friend, Kinlink offers to take them off the relay too.

## Limits and removal

The relay allows 64 IDs, 4 connections at a time from one address that have not proved who they are, 16 from one IPv6 block (/48) and 64 in all, one active connection per ID, 512 packets and 4 MiB per second, and 64 KiB per packet. Cloudflare's free plan has daily limits. When they run out, the relay stops until the next day. On a paid plan it goes on and can cost money. Every request counts, also from strangers. One person who knows the address can use the limit up, so give it only to friends. They can't get in or read anything. If it happens, remove the relay and make a new one. Current limits: https://developers.cloudflare.com/durable-objects/platform/pricing/

To remove a relay made by hand, choose something else in Kinlink on both PCs, then run `npx wrangler delete` in `relay-worker` and check the dashboard. Finish with `npx wrangler logout`.

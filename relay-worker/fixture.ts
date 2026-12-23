// Local test only. Production entrypoint is index.ts.
import worker, { Room as Relay } from "./index";
export default {
  async fetch(req: Request, env: Parameters<typeof worker.fetch>[1]) {
    if (new URL(req.url).pathname === "/fixture/egress") {
      if (req.headers.get("authorization") !== "Bearer " + env.ADMIN_SECRET)
        return new Response(null, { status: 403 });
      return fetch("https://kinlink-fixture.invalid/");
    }
    return worker.fetch(req, env);
  },
};
export class Room extends Relay {
  private readonly generation = crypto.randomUUID();
  override async fetch(req: Request) {
    if (new URL(req.url).pathname === "/admin/generation")
      return new Response(this.generation);
    return super.fetch(req);
  }
}

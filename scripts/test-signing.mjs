import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

// Signs the fixture repository's commits with a new key kept in `directory`.
export function configureCommitSigning(directory, git, email) {
  const key = join(directory, "signing-key");
  const signers = join(directory, "allowed-signers");
  execFileSync("ssh-keygen", ["-q", "-t", "ed25519", "-N", "", "-f", key]);
  writeFileSync(signers, `${email} ${readFileSync(`${key}.pub`, "utf8")}`);
  git("config", "gpg.format", "ssh");
  git("config", "gpg.ssh.program", "ssh-keygen");
  git("config", "gpg.ssh.allowedSignersFile", signers);
  git("config", "user.signingkey", key);
  git("config", "commit.gpgsign", "true");
}

import crypto from "node:crypto";

const TOKEN_V1_PREFIX = "enc:v1:";
const TOKEN_V2_PREFIX = "enc:v2:";

function deriveKeyV1(secret: string): Buffer {
  return crypto.createHash("sha256").update(secret).digest();
}

function deriveKeyV2(secret: string): Buffer {
  return Buffer.from(
    crypto.hkdfSync("sha256", Buffer.from(secret, "utf8"), Buffer.alloc(32), Buffer.from("plaid-token-aes-key"), 32),
  );
}

export function encryptPlaidAccessToken(token: string, secret: string): string {
  const iv = crypto.randomBytes(12);
  const key = deriveKeyV2(secret);
  const cipher = crypto.createCipheriv("aes-256-gcm", key, iv);
  const encrypted = Buffer.concat([cipher.update(token, "utf8"), cipher.final()]);
  const tag = cipher.getAuthTag();
  return `${TOKEN_V2_PREFIX}${iv.toString("base64url")}.${tag.toString("base64url")}.${encrypted.toString("base64url")}`;
}

export function decryptPlaidAccessToken(storedValue: string, secret: string): string {
  let key: Buffer;
  let serialized: string;

  if (storedValue.startsWith(TOKEN_V2_PREFIX)) {
    key = deriveKeyV2(secret);
    serialized = storedValue.slice(TOKEN_V2_PREFIX.length);
  } else if (storedValue.startsWith(TOKEN_V1_PREFIX)) {
    key = deriveKeyV1(secret);
    serialized = storedValue.slice(TOKEN_V1_PREFIX.length);
  } else {
    return storedValue;
  }

  const [ivEncoded, tagEncoded, payloadEncoded] = serialized.split(".");

  if (!ivEncoded || !tagEncoded || !payloadEncoded) {
    throw new Error("Invalid encrypted Plaid token format");
  }

  const iv = Buffer.from(ivEncoded, "base64url");
  const tag = Buffer.from(tagEncoded, "base64url");
  const payload = Buffer.from(payloadEncoded, "base64url");

  const decipher = crypto.createDecipheriv("aes-256-gcm", key, iv);
  decipher.setAuthTag(tag);
  return Buffer.concat([decipher.update(payload), decipher.final()]).toString("utf8");
}

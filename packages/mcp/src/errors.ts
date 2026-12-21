/**
 * Server-originated failures reuse DeckProbe's error envelope so a consumer
 * parses one error grammar everywhere. `origin` is what tells the two apart:
 * an engine envelope carries `exit_code` and `tool_version`, a server envelope
 * carries `origin: "mcp-server"`.
 */
export interface ServerErrorEnvelope {
  schema_version: 2;
  status: "error";
  error: {
    code: string;
    message: string;
    origin: "mcp-server";
  };
}

export class ServerError extends Error {
  readonly code: string;
  readonly hint: string | undefined;

  constructor(code: string, message: string, hint?: string) {
    super(message);
    this.name = "ServerError";
    this.code = code;
    this.hint = hint;
  }

  envelope(): ServerErrorEnvelope {
    return {
      schema_version: 2,
      status: "error",
      error: { code: this.code, message: this.message, origin: "mcp-server" },
    };
  }
}

/** A bad `DECKPROBE_MCP_*` value. Raised at startup so the operator sees it immediately. */
export class ConfigError extends Error {
  constructor(message: string) {
    super(message);
    this.name = "ConfigError";
  }
}

# Cloudflare Tunnel

Do not connect this preview to Cloudflare Tunnel. It has no remote HTTP transport or OAuth owner authorization. An unguessable hostname is not authentication. A future compatible deployment must implement MCP Streamable HTTP, OAuth discovery and authorization-code PKCE, resource/audience validation, exact redirect URIs, owner-only consent, and host/origin checks before tunneling. It must not put an incompatible interactive access page in front of `/mcp`.

# Claude

With Claude Desktop/Code configured for local MCP, add `mygarmin` as a stdio server using command `mygarmin` and argument `serve --stdio`. If installed outside `PATH`, use the executable's full path. Run `mygarmin init` first in a terminal so credentials stay out of chat and MCP arguments. Exact config file shape depends on Claude client version; consult its current local MCP settings documentation.

Remote HTTP is not implemented. Claude's remote connector OAuth requirements have not been verified for this preview.

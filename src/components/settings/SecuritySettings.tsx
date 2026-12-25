import { SettingsGroup } from "../controls/SettingsGroup";
import { FetchNumber, FetchSwitch } from "./FetchSettingControls";

export function SecuritySettings() {
  return (
    <div>
      <SettingsGroup>
        <FetchSwitch
          setting="httpAllowed"
          label="Allow unencrypted HTTP"
          description="Off by default. Allows HTTP requests routed through Xaga’s network proxy, including feed requests and article-loader requests that use the proxy. HTTP traffic can be read and changed in transit. Xaga still changes http:// to https:// when it saves an address or requests a feed. Changes apply to new proxy requests; existing connections are unaffected. WebKit can bypass the proxy for some local requests, so this control does not enforce all webview traffic."
        />
        <FetchSwitch
          setting="connectNonstandardPortsAllowed"
          label="Allow HTTPS connections on other ports"
          description="Off by default. Xaga’s proxy permits CONNECT tunnels only to port 443. Enabling this permits tunnels to any port for feeds and article loads routed through the proxy, increasing the services a website can reach. Destination address checks still apply; the proxy cannot inspect traffic inside a tunnel. Changes apply to new tunnels, not existing connections. WebKit requests that bypass the proxy are not covered."
        />
        <FetchNumber
          setting="maxRedirects"
          label="Maximum redirects"
          maximum={10n}
          unit="hops"
          description="Defaults to 3. Zero refuses the first redirect. Limits redirects for feeds and for the first page load of an article. Raising the limit lets both follow more website-selected destinations. Applies to the next feed add, refresh, or import and the next article load. Does not limit redirects after an article’s first page starts loading."
        />
      </SettingsGroup>
    </div>
  );
}

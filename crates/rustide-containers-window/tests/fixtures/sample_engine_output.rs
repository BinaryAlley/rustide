//! What the client of a container engine prints, with sample names, in the formats of its documentation: for the answers of a
//! [`crate::fixtures::FakeEngineProgram`].

use serde_json::{Value, json};

/// Returns the identifier of a sample container: `digit`, which is one of `0` to `9` and `a` to `f`, 64 times.
pub fn container_id(digit: char) -> String {
    digit.to_string().repeat(64)
}

/// Returns the identifier of a sample image: `sha256:` and `digit` 64 times.
pub fn image_id(digit: char) -> String {
    format!("sha256:{}", container_id(digit))
}

/// The label that the Compose tool gives the containers of a project, whose value the listing of containers prints behind each object.
const COMPOSE_PROJECT_LABEL: &str = "com.docker.compose.project";

/// Returns the line that the client's listing of containers prints for the container `id` called `name`, which was made from `image`, is in `state` and
/// carries `labels`, each a name and its value. The line is what the template of the listing gives: the object that describes the container, in which the
/// labels are one text of `name=value`, sorted, with commas between them, then a space, then the value of the label of the Compose
/// project as a JSON text, which is empty for a container without that label.
pub fn container_line(id: &str, name: &str, image: &str, state: &str, labels: &[(&str, &str)]) -> String {
    let mut written: Vec<String> = labels.iter().map(|(label, value)| format!("{label}={value}")).collect();
    written.sort_unstable();
    let label_text = written.join(",");
    let project = labels.iter().find(|(label, _)| *label == COMPOSE_PROJECT_LABEL).map_or("", |(_, value)| *value);
    let line = json!({
        "Command": "\"dotnet WebShop.dll\"",
        "CreatedAt": "2026-12-01 10:00:00 +0000 UTC",
        "ID": id,
        "Image": image,
        "Labels": label_text,
        "LocalVolumes": "0",
        "Mounts": "",
        "Names": name,
        "Networks": "bridge",
        "Ports": "",
        "RunningFor": "2 hours ago",
        "Size": "0B",
        "State": state,
        "Status": "Up 2 hours",
    });
    format!("{line} {}\n", json!(project))
}

/// Returns the line that the client's listing of images prints for the image `id` with the name `repository` and the tag `tag`. An image without a name has
/// `<none>` for both.
pub fn image_line(id: &str, repository: &str, tag: &str) -> String {
    let line = json!({
        "Containers": "N/A",
        "CreatedAt": "2026-11-20 08:00:00 +0000 UTC",
        "CreatedSince": "4 weeks ago",
        "Digest": "<none>",
        "ID": id,
        "Repository": repository,
        "SharedSize": "N/A",
        "Size": "87.7MB",
        "Tag": tag,
        "UniqueSize": "N/A",
    });
    format!("{line}\n")
}

/// Returns what the client prints as the description of the container `id`: one with two environment variables, two labels, two ports of which one is
/// mapped, and two mounts.
pub fn container_description(id: &str) -> String {
    let description = json!([{
        "Id": id,
        "Name": "/web-shop",
        "State": { "Status": "running", "Running": true },
        "Config": {
            "Env": ["SHOP_NAME=Sample Shop", "SHOP_KEY=sample-secret", "EMPTY"],
            "Labels": { "maintainer": "sample", "com.docker.compose.project": "shop" },
        },
        "NetworkSettings": {
            "Ports": {
                "80/tcp": [{ "HostIp": "0.0.0.0", "HostPort": "8080" }],
                "443/tcp": null,
            },
        },
        "Mounts": [
            { "Type": "volume", "Name": "shop-data", "Source": "/var/lib/sample/volumes/shop-data/_data", "Destination": "/data", "Driver": "local", "RW": true },
            { "Type": "bind", "Source": "/home/sample/settings", "Destination": "/settings", "Mode": "ro", "RW": false },
        ],
    }]);
    pretty(&description)
}

/// Returns what the client prints as the description of the image `id` with the names `tags`: one with two labels.
pub fn image_description(id: &str, tags: &[&str]) -> String {
    let description = json!([{
        "Id": id,
        "RepoTags": tags,
        "Config": { "Labels": { "version": "1.0", "maintainer": "sample" }, "Env": ["PATH=/usr/bin"] },
        "Size": 87_700_000,
    }]);
    pretty(&description)
}

/// Returns the line that the client's history of an image prints for the step that ran `created_by` and added `size`.
pub fn history_line(created_by: &str, size: &str) -> String {
    let line = json!({
        "Comment": "",
        "CreatedAt": "2026-11-20T08:00:00Z",
        "CreatedBy": created_by,
        "CreatedSince": "4 weeks ago",
        "ID": "<missing>",
        "Size": size,
    });
    format!("{line}\n")
}

/// Returns the line that the client's log prints for `text`, written at the second `second` of a sample minute.
pub fn log_line(second: u32, text: &str) -> String {
    format!("2026-12-22T10:00:{second:02}.000000000Z {text}\n")
}

/// Returns `value` as the client prints a description: on several lines, indented.
fn pretty(value: &Value) -> String {
    serde_json::to_string_pretty(value).map_or_else(|_| value.to_string(), |text| format!("{text}\n"))
}

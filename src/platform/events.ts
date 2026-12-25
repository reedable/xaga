// The event names the rust layer raises, generated from its event enums:
//   DOMAIN_EVENT ↔ DomainEvent  (crates/xaga-core/src/events.rs)
//   APP_EVENT    ↔ AppEvent     (src-tauri/src/events.rs)
// Each rust variant holds the event's payload.
export {
  APP_EVENT,
  DOMAIN_EVENT,
  type AppEvent,
  type DomainEvent,
} from "./generated/names";

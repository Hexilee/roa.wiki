## Roa Cookbook

### Middleware
All code runs in middlewares.

#### Cascading
Like koajs, middleware suspends and passes control to "downstream" by invoking `next().await`.Then control flows back "upstream" when `next().await` returns.

The following example responds with "Hello World", however first the request flows through the x-response-time and logging middleware to mark when the request started, then continue to yield control through the response middleware. When a middleware invokes next() the function suspends and passes control to the next middleware defined.
After there are no more middleware to execute downstream, the stack will unwind and each middleware is resumed to perform its upstream behaviour.

```rust
use roa::core::App;
use roa::preload::*;
use log::info;
use std::error::Error as StdError;
use std::time::Instant;

#[async_std::main]
async fn main() -> Result<(), Box<dyn StdError>> {
    let mut app = App::new(());
    // logger
    app.gate_fn(|ctx, next| async move {
      next().await?;
      let rt = ctx.resp().await.must_get("x-response-time")?.to_owned();
      info!("{} {} - {}", ctx.method().await, ctx.uri().await, rt);
      Ok(())
    });

    // x-response-time
    app.gate_fn(|mut ctx, next| async move {
        let start = Instant::now();
        next().await?;
        let ms = start.elapsed().as_millis();
        ctx.resp_mut().await.insert("x-response-time", format!("{}ms", ms))?;
        Ok(())
    });

    // response
    app.end(|mut ctx| async move {
        ctx.write_text("Hello, World").await
    });

    app.listen("127.0.0.1:8000", |addr| {
        info!("Server is listening on {}", addr)
    })?
    .await?;
    Ok(())
}
```

#### Kinds of Middlewares

There are two kinds of middlewares, the one is functional middlewares, the another is trait middlewares.

-  **Normal Functional Middlewares**

A normal functional middleware is an object implements `Fn` trait:

```rust
use roa::core::{Context, Next, Result, State, Middleware};
use std::future::Future;

fn is_normal<S, F>(
    middleware: impl 'static + Send + Sync + Fn(Context<S>, Next) -> F
) -> impl Middleware<S>
where S: State,
      F: 'static + Send + Future<Output=Result> 
{
    middleware
}

is_normal(|_ctx: Context<()>, next| next());
```

Both of function pointers and closures are middlewares:

```rust
use roa::core::{Middleware, Context, Next, Result, State};

fn is_middleware<S: State>(_: impl Middleware<S>) {}

async fn function_ptr(_ctx: Context<()>, next: Next) -> Result {
    next().await
}

// capture a variable to avoid matching lambda as function pointer.
let x = 0;
// moving is necessary to confirm closure is static.
let closure = move |ctx: Context<()>, next: Next| async move {
    let x = x;
    next().await
};

is_middleware(function_ptr);
is_middleware(closure);
```

- **Endpoints**

Another kind of functional middlewares is endpoints,
whose type is `fn<S, F>(Context<S>) -> F where F: 'static + Send + Future<Output=Result>`.

Endpoints never invoke next middleware.

```rust
use roa::core::{Middleware, Context, Result, State};
use std::future::Future;

fn is_middleware<S: State>(_: impl Middleware<S>) {}

async fn endpoint(_: Context<()>) -> Result {
    Ok(())
}
// `fn(Context<()>) -> impl 'static + Send + Future<Output=Result>` is a function pointer
// which returns value of a existential type.
//
// `fn<F>(Context<()>) -> F where F: 'static + Send + Future<Output=Result>` is a template.
//
// They are different!
//
// is_middleware(endpoint); compile fails!

fn to_middleware<F>(middleware: fn(Context<()>) -> F) -> impl Middleware<()>
where F: 'static + Send + Future<Output=Result> {
    middleware
}

is_middleware(to_middleware(endpoint))
```

- **Trait Middlewares**

A trait middleware is an object implementing trait `Middleware`.

```rust
use roa::core::{State, Middleware, async_trait, Context, Next, Result};
use async_std::sync::Arc;
use std::time::Instant;

fn is_middleware(_: impl Middleware<()>) {}

struct Logger;

#[async_trait]
impl <S: State> Middleware<S> for Logger {
    async fn handle(self:Arc<Self>, ctx: Context<S>, next: Next) -> Result {
        let start = Instant::now();
        let result = next().await;
        println!("time elapsed: {}ms", start.elapsed().as_millis());
        result
    }
}

is_middleware(Logger);
```

#### Error Handling

You can catch or straightly throw out an error returned by next.

```rust
use roa::core::{App, throw, StatusCode};
use async_std::task::spawn;
use log::info;

#[async_std::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    App::new(())
        .gate_fn(|ctx, next| async move {
            // catch
            if let Err(err) = next().await {
                // teapot is ok
                if err.status_code != StatusCode::IM_A_TEAPOT {
                    return Err(err)
                }
            }
            Ok(())
        })
        .gate_fn(|ctx, next| async move {
            next().await?; // just throw
            unreachable!()
        })
        .end(|_ctx| async move {
            throw!(StatusCode::IM_A_TEAPOT, "I'm a teapot!")
        })
        .listen("127.0.0.1:8000", |addr| {
            info!("Server is listening on {}", addr)
        })?
        .await?;
    Ok(())
}
```

- **error_handler**

App has an error_handler to handle error thrown by the top middleware.
This is the error_handler:

```rust
use roa::core::{Context, Error, Result, Model, ErrorKind};
pub async fn error_handler<M: Model>(mut context: Context<M>, err: Error) -> Result {
    // set status code to err.status_code.
    context.resp_mut().await.status = err.status_code;
    if err.expose {
        // write err.message to response body if err.expose.
        context.resp_mut().await.write_str(&err.message);
    }
    if err.kind == ErrorKind::ServerError {
        // thrown to hyper
        Err(err)
    } else {
        // caught
        Ok(())
    }
}
```

Errors thrown by this error_handler will be handled by hyper.

### Context

A structure to pass response, request and other data between middlewares.

Type of the first parameter in a middleware.

- **Example**

```rust
use roa::core::App;
use log::info;
use async_std::fs::File;

#[async_std::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let server = App::new(())
        .gate_fn(|ctx, next| async move {
            info!("{} {}", ctx.method().await, ctx.uri().await);
            next().await
        })
        .end(|mut ctx| async move {
            ctx.resp_mut().await.write(File::open("assets/welcome.html").await?);
            Ok(())
        })
        .listen("127.0.0.1:8000", |addr| {
            info!("Server is listening on {}", addr)
        })?;
    server.await;
    Ok(())
}
```

There are too many build-in methods and extensions in `Context`, however, only the data passing will be talked about in this section.

#### Storage

There is a scoped storage in `Context`.

```rust
use roa::core::App;
use async_std::task::spawn;
use http::{StatusCode, Method};

struct Symbol;
struct AnotherSymbol;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (addr, server) = App::new(())
        .gate_fn(|mut ctx, next| async move {
            ctx.store::<Symbol>("id", "1".to_owned()).await;
            next().await
        })
        .end(|ctx| async move {
            assert_eq!(1, ctx.load::<Symbol>("id").await.unwrap().parse::<i32>()?);
            assert!(ctx.load::<AnotherSymbol>("id").await.is_none());
            Ok(())
        })
        .run_local()?;
    spawn(server);
    let resp = reqwest::get(&format!("http://{}/path", addr)).await?;
    assert_eq!(StatusCode::OK, resp.status());
    Ok(())
}
```

Each type has a namespace to store and load key-value pair in storage, you can define a type as a unique symbol, others cannot access this namespace without this symbol.

This storage can only be used to store string key-value pair, like query pairs, router parameters, and parsed headers. 

#### State 

If you want to pass rust objects between middleware, you can use state.

```rust
use roa::core::{App, Model};
use log::info;
use async_std::task::spawn;
use http::StatusCode;

// define custom model
struct AppModel {
    default_id: u64,
}

// define custom state
struct AppState {
    id: u64,
}

impl AppModel {
    fn new() -> Self {
        Self {
            default_id: 0,
        }
    }
}

// implement Model for custom model
impl Model for AppModel {
    type State = AppState;
    fn new_state(&self) -> Self::State {
        AppState {
            id: self.default_id,
        }
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // construct a new model and pass it to App.
    let (addr, server) = App::new(AppModel::new())
        .gate_fn(|mut ctx, next| async move {
            ctx.state_mut().await.id = 1;
            next().await
        })
        .end(|ctx| async move {
            let id = ctx.state().await.id;
            assert_eq!(1, id);
            Ok(())
        })
        .run_local()?;
    spawn(server);
    let resp = reqwest::get(&format!("http://{}", addr)).await?;
    assert_eq!(StatusCode::OK, resp.status());
    Ok(())
}
```

Each time a new context would be constructed, the `app.model.new_state` will be invoked to generate new state and pass it by context.

You can use `Context::state()` to get a immutable reference or `Context::state_mut()` to get a 

`Model` and `State` are both `()` by default, you can define custom model and state type by implement trait `Model` for your model.

- **constraint**

You can constrain type of `State` in a common approach middleware. 

```rust
use roa::core::{Context, State, Result, async_trait};
use serde::Serialize;
use serde::de::DeserializeOwned;

#[async_trait]
trait Cache {
    async fn store<B: Serialize>(&self, object: &B) -> Result;
    
    async fn load<B: DeserializeOwned>(&self, id: usize) -> Result<Option<B>>;
}

async fn cache_task<S>(ctx: Context<S>, next: Next) -> Result 
where S: State + Cache
{
    // do some job
    unimplemented!()
}
```

### Body
#### File
#### JSON
#### Form
#### HTML Template
#### Multipart
### Header
### Query
### Router
### Authentication
#### Cookie
#### JWT
### Runtime
### Other Useful Extensions
#### Compress
#### Logger
#### CORS
#### Forward
### Protocol
#### Websocket
#### HTTPS 







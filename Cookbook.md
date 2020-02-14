## Roa Cookbook

### Middleware
All code runs in middlewares.

#### Cascading
Like koajs, middleware suspends and passes control to "downstream" by invoking `next().await`.Then control flows back "upstream" when `next().await` returns.

The following example responds with "Hello World", however first the request flows through the x-response-time and logging middleware to mark when the request started, then continue to yield control through the response middleware. When a middleware invokes next() the function suspends and passes control to the next middleware defined.
After there are no more middleware to execute downstream, the stack will unwind and each middleware is resumed to perform its upstream behaviour.

```rust,no_run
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
    app.gate_fn(|ctx, next| async move {
        let start = Instant::now();
        next().await?;
        let ms = start.elapsed().as_millis();
        ctx.resp_mut().await.insert("x-response-time", format!("{}ms", ms))?;
        Ok(())
    });

    // response
    app.end(|ctx| async move {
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

```rust,no_run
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

```rust,no_run
use roa_core::{Context, Error, Result, Model, ErrorKind};
pub async fn error_handler<M: Model>(context: Context<M>, err: Error) -> Result {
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
#### Storage
#### State 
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






